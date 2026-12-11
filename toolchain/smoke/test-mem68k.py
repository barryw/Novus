"""Check 68k memory builtins against byte-loop models, including overlap."""

import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from fsuae_kick import kick

llvm_bin = Path(sys.argv[1])
root = Path(__file__).resolve().parents[1]
assembly = root / "rust/library/compiler-builtins/compiler-builtins/src/mem/m68k.s"
vectors = Path(__file__).with_name("mem68k-vectors.c")

with tempfile.TemporaryDirectory() as temporary:
    directory = Path(temporary)
    start = directory / "start.s"
    start.write_text('.section .text.start,"ax"\n.globl _start\n_start:\n'
                     '    jsr check_memory\n    rts\n')
    for cpu in ("68020", "68030", "68040", "68060"):
        objects = [directory / f"{cpu}-{name}.o" for name in ("start", "mem", "vectors")]
        selected_assembly = directory / f"{cpu}-mem.s"
        use_move16 = int(cpu in ("68040", "68060"))
        selected_assembly.write_text(assembly.read_text().replace("{move16}", str(use_move16)))
        subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", f"-mcpu=M{cpu}",
                        "-filetype=obj", "-o", objects[0], start], check=True)
        subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", f"-mcpu=M{cpu}",
                        "-filetype=obj", "-o", objects[1], selected_assembly], check=True)
        disassembly = subprocess.check_output([llvm_bin / "llvm-objdump", f"--mcpu=M{cpu}",
                                               "-d", objects[1]], text=True)
        if ("move16" in disassembly) != bool(use_move16):
            raise RuntimeError(f"wrong MOVE16 selection for {cpu}")
        symbols = subprocess.check_output([llvm_bin / "llvm-nm", "--format=posix",
                                           objects[1]], text=True)
        if not all(f"{name} W " in symbols for name in ("memcpy", "memmove", "memset")):
            raise RuntimeError(f"memory builtins lost weak linkage for {cpu}")
        subprocess.run([llvm_bin / "clang", "-target", "m68k-unknown-amigaos",
                        f"-mcpu={cpu}", "-O2", "-ffreestanding", "-fno-builtin",
                        "-nostdlib", "-c", vectors, "-o", objects[2]], check=True)
        elf = directory / f"{cpu}.elf"
        hunk = directory / cpu
        subprocess.run([llvm_bin / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                        "--gc-sections", "-T", root / "amiga-link/amiga.ld",
                        "-o", elf, *objects], check=True)
        subprocess.run([llvm_bin / "llvm-amiga-hunk", elf, hunk], check=True)
        if "--vamos" in sys.argv[2:]:
            # 68040 runs the common instruction subset; FS-UAE checks actual CPU profiles.
            subprocess.run(["vamos", "-C", "68040", "--vols-base-dir",
                            directory / f"volumes-{cpu}", hunk], check=True)
        if "--fsuae" in sys.argv[2:]:
            drive = directory / f"drive-{cpu}"
            (drive / "S").mkdir(parents=True)
            shutil.copy2(hunk, drive / "memtest")
            (drive / "S/Startup-Sequence").write_text(
                "FailAt 200\n" + kick(drive, llvm_bin) + "memtest\nEcho $RC >SYS:mem-result.txt\n")
            config = directory / f"{cpu}.fs-uae"
            config.write_text((root / "smoke/fsuae-profiles" / f"{cpu}.fs-uae").read_text()
                              + f"base_dir = {directory / f'base-{cpu}'}\n"
                              + f"kickstart_file = {os.environ.get('KICKSTART', str(Path.home() / 'Documents/FS-UAE/Kickstarts/kicka1200.rom'))}\n"
                              + f"hard_drive_0 = {drive}\nhard_drive_0_label = DH0\n"
                              + "uae_cpu_speed = max\nbsdsocket_library = 0\n"
                              + "fullscreen = 0\ninitial_input_grab = 0\nautomatic_input_grab = 0\nvolume = 0\n")
            log = directory / f"{cpu}.log"
            with log.open("w") as stream:
                process = subprocess.Popen([os.environ.get("FSUAE", "/Applications/FS-UAE.app/Contents/MacOS/fs-uae"), config],
                                           stdout=stream, stderr=subprocess.STDOUT)
                try:
                    result = drive / "mem-result.txt"
                    deadline = time.monotonic() + 120
                    while not result.exists() and time.monotonic() < deadline:
                        if process.poll() is not None:
                            raise RuntimeError(f"FS-UAE {cpu} exited early: {log.read_text()[-1000:]}")
                        time.sleep(0.5)
                    if not result.exists() or result.read_text().strip() != "0":
                        raise RuntimeError(f"FS-UAE {cpu} memory check failed: {result.read_text() if result.exists() else 'timeout'}")
                finally:
                    process.terminate()
                    try:
                        process.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait()
        print(f"PASS {cpu} memory builtins ({hunk.stat().st_size} bytes)", flush=True)
