"""Run LLVM Rust std class, ROM, and handler clients under AmigaOS."""

import os
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

from fsuae_kick import kick

root = Path(__file__).resolve().parents[1]
binaries = root / "crates/target/m68020-unknown-amigaos/release"
files = ("classprobe", "romprobe", "handlerprobe", "boopsi-stub.image",
         "rom-stub.rommod", "handler-stub.handler", "probehandler.handler")
for name in files:
    if not (binaries / name).is_file():
        raise FileNotFoundError(f"build LLVM artifact first: {name}")
fsuae = Path(os.environ.get("FSUAE", "/Applications/FS-UAE.app/Contents/MacOS/fs-uae"))
kickstart = Path(os.environ.get("KICKSTART", str(Path.home() / "Documents/FS-UAE/Kickstarts/kicka1200.rom")))
if not fsuae.is_file() or not kickstart.is_file():
    raise FileNotFoundError("FS-UAE or A1200 Kickstart missing")

with tempfile.TemporaryDirectory() as directory:
    directory = Path(directory)
    drive = directory / "dh0"
    for folder in ("S", "Libs", "L"):
        (drive / folder).mkdir(parents=True, exist_ok=True)
    for name in files[:3]:
        shutil.copy2(binaries / name, drive / name)
    shutil.copy2(binaries / "boopsi-stub.image", drive / "Libs/boopsi-stub.image")
    shutil.copy2(binaries / "rom-stub.rommod", drive / "rom-stub.rommod")
    shutil.copy2(binaries / "handler-stub.handler", drive / "L/handler-stub.handler")
    shutil.copy2(binaries / "probehandler.handler", drive / "L/probehandler.handler")
    (drive / "S/Startup-Sequence").write_text(
        kick(drive)
        + "classprobe SYS:Libs/boopsi-stub.image boopsi-stub.image >SYS:class-result.txt\n"
        "romprobe SYS:rom-stub.rommod rom-stub.resource >SYS:rom-result.txt\n"
        "handlerprobe SYS:L/handler-stub.handler SYS:L/probehandler.handler >SYS:handler-result.txt\n"
        # Last: a panic that is not caught hangs the machine here.
        "romprobe SYS:rom-stub.rommod rom-stub.resource panic >SYS:rom-panic-result.txt\n"
        "classprobe SYS:Libs/boopsi-stub.image boopsi-stub.image panic >SYS:class-panic-result.txt\n"
        "echo done >SYS:probes-done.txt\n"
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
            expected = {
                "class-result.txt": "PASS class library and dispatcher",
                "rom-result.txt": "PASS ROM resource resident",
                "handler-result.txt": "PASS DOS handler startup, dispatch, and stop\n"
                                      "PASS handler serve stop\nPASS handler serve panic\n"
                                      "PASS handler run panic\nPASS handler start without memory\n"
                                      "PASS handler shared image\n"
                                      "PASS handler restart of a unit with no handler name\n"
                                      "PASS handler second mount with an image\n"
                                      "PASS handler sys stop",
                "rom-panic-result.txt": "PASS ROM resident panic refused",
                "class-panic-result.txt": "PASS class panic fails only its call",
            }
            deadline = time.monotonic() + 90
            while time.monotonic() < deadline:
                # Checked before the results are read: once every probe has
                # finished, a failure is reported with every line they wrote.
                done = (drive / "probes-done.txt").exists()
                if all((drive / name).exists() for name in expected):
                    output = {name: (drive / name).read_text(errors="replace")
                              for name in expected}
                    if all(expected[name] in output[name] for name in expected):
                        for name in expected:
                            print(expected[name])
                        break
                    if done:
                        raise RuntimeError(str(output))
                if process.poll() is not None:
                    raise RuntimeError(f"FS-UAE exited {process.returncode}: {log.read_text()[-1500:]}")
                time.sleep(1)
            else:
                partial = {name: (drive / name).read_text(errors="replace")
                           for name in expected if (drive / name).exists()}
                raise TimeoutError(f"native results missing: {partial}; log: {log.read_text()[-1500:]}")
        finally:
            process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
