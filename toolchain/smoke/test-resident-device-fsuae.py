"""Load LLVM-linked Exec device or BOOPSI class under AmigaOS."""

import os
import sys
import shutil
import subprocess
import tempfile
import time
from pathlib import Path
from runpy import run_path


root = Path(__file__).resolve().parents[1]
builder = run_path(str(root / "build-resident-llvm.py"))
llvm = builder["LLVM"]
package = next((arg.split("=", 1)[1] for arg in sys.argv[1:]
                if arg.startswith("--package=")), None)
kind = next((arg.split("=", 1)[1] for arg in sys.argv[1:]
             if arg.startswith("--kind=")), "device")
if kind not in ("device", "boopsi"):
    raise ValueError("FS-UAE resident smoke supports device or boopsi")
package = package or ("device-stub" if kind == "device" else "boopsi-stub")
artifact = builder["build"](kind, package)
fsuae = Path(os.environ.get("FSUAE", "/Applications/FS-UAE.app/Contents/MacOS/fs-uae"))
kickstart = Path(os.environ.get("KICKSTART", str(Path.home() / "Documents/FS-UAE/Kickstarts/kicka1200.rom")))
if not fsuae.is_file() or not kickstart.is_file():
    raise FileNotFoundError("FS-UAE or A1200 Kickstart ROM missing")

with tempfile.TemporaryDirectory() as directory:
    directory = Path(directory)
    drive = directory / "dh0"
    (drive / "S").mkdir(parents=True)
    destination = "Devs" if kind == "device" else "Libs"
    (drive / destination).mkdir()
    shutil.copy2(artifact, drive / destination / artifact.name)
    source = Path(__file__).with_name(f"resident-{'device' if kind == 'device' else 'class'}-client.s")
    client_source = directory / "client.s"
    default_name = "device-stub.device" if kind == "device" else "boopsi-stub.class"
    client_source.write_text(source.read_text().replace(default_name, artifact.name))
    object_file = directory / "client.o"
    elf = directory / "client.elf"
    client = f"resident-{'device' if kind == 'device' else 'class'}-client"
    hunk = drive / client
    subprocess.run([llvm / "llvm-mc", "-triple=m68k", "-mcpu=M68020",
                    "-filetype=obj", "-o", object_file, client_source], check=True)
    subprocess.run([llvm / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                    "--gc-sections", "-T", root / "amiga-link/amiga.ld",
                    "-o", elf, object_file], check=True)
    subprocess.run([llvm / "llvm-amiga-hunk", elf, hunk], check=True)
    (drive / "S/Startup-Sequence").write_text(
        f"{client} >SYS:resident-result.txt\n"
    )
    config = directory / "test.fs-uae"
    config.write_text(
        f"[fs-uae]\nbase_dir = {directory / 'base'}\namiga_model = A1200/020\n"
        f"kickstart_file = {kickstart}\nchip_memory = 2048\nfast_memory = 8192\n"
        f"hard_drive_0 = {drive}\nhard_drive_0_label = DH0\nfullscreen = 0\n"
        "initial_input_grab = 0\nautomatic_input_grab = 0\nvolume = 0\n"
    )
    log = directory / "fsuae.log"
    with log.open("w") as stream:
        process = subprocess.Popen([fsuae, config], stdout=stream, stderr=subprocess.STDOUT)
        try:
            deadline = time.monotonic() + 90
            result = drive / "resident-result.txt"
            while time.monotonic() < deadline:
                if result.exists():
                    output = result.read_text(errors="replace")
                    if f"PASS LLVM {'device' if kind == 'device' else 'class'}" in output:
                        print(output.strip())
                        break
                    if f"FAIL LLVM {'device' if kind == 'device' else 'class'}" in output:
                        raise RuntimeError(output.strip())
                if process.poll() is not None:
                    raise RuntimeError(f"FS-UAE exited {process.returncode}: {log.read_text()[-1500:]}")
                time.sleep(1)
            else:
                raise TimeoutError(f"device result missing: {log.read_text()[-1500:]}")
        finally:
            process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
