"""Check 68k memory builtins against byte-loop models, including overlap."""

import subprocess
import sys
import tempfile
from pathlib import Path


llvm_bin = Path(sys.argv[1])
root = Path(__file__).resolve().parents[1]
assembly = root / "rust/library/compiler-builtins/compiler-builtins/src/mem/m68k.s"
vectors = Path(__file__).with_name("mem68k-vectors.c")

with tempfile.TemporaryDirectory() as temporary:
    directory = Path(temporary)
    start = directory / "start.s"
    start.write_text('.section .text.start,"ax"\n.globl _start\n_start:\n'
                     '    jsr check_memory\n    rts\n')
    for cpu in ("68020", "68030", "68040", "68060", "68080"):
        objects = [directory / f"{cpu}-{name}.o" for name in ("start", "mem", "vectors")]
        subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", f"-mcpu=M{cpu}",
                        "-filetype=obj", "-o", objects[0], start], check=True)
        subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", f"-mcpu=M{cpu}",
                        "-filetype=obj", "-o", objects[1], assembly], check=True)
        symbols = subprocess.check_output([llvm_bin / "llvm-nm", "--format=posix",
                                           objects[1]], text=True)
        assert all(f"{name} W " in symbols for name in ("memcpy", "memmove", "memset"))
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
        print(f"PASS {cpu} memory builtins ({hunk.stat().st_size} bytes)")
