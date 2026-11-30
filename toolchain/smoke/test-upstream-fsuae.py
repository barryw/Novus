"""Run a Rust upstream test Hunk on a disposable FS-UAE boot."""

import argparse
import os
import re
import subprocess
import tempfile
import time
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("program", type=Path)
parser.add_argument("--cpu", choices=("68020", "68030", "68040", "68060"), default="68020")
parser.add_argument("--filter")
parser.add_argument("--list", action="store_true")
args = parser.parse_args()
if args.filter and not re.fullmatch(r"[A-Za-z0-9_:]+", args.filter):
    parser.error("filter must be a Rust test name")
if not args.program.is_file():
    parser.error(f"test Hunk missing: {args.program}")
fsuae = Path(os.environ.get("FSUAE", "/Applications/FS-UAE.app/Contents/MacOS/fs-uae"))
kickstart = Path(os.environ.get("KICKSTART", str(Path.home() / "Documents/FS-UAE/Kickstarts/kicka1200.rom")))
if not fsuae.is_file() or not kickstart.is_file():
    parser.error("FS-UAE or A1200 Kickstart missing")

with tempfile.TemporaryDirectory() as directory:
    directory = Path(directory)
    drive = directory / "dh0"
    (drive / "S").mkdir(parents=True)
    (drive / "testsuite").write_bytes(args.program.read_bytes())
    options = " --list" if args.list else " --test-threads=1 --exclude-should-panic"
    if args.filter:
        options += f" {args.filter}"
    (drive / "S/Startup-Sequence").write_text(
        f"testsuite{options} >SYS:upstream-result.txt\nEcho finished >SYS:upstream-done.txt\n"
    )
    config = directory / "test.fs-uae"
    config.write_text(
        (Path(__file__).with_name("fsuae-profiles") / f"{args.cpu}.fs-uae").read_text()
        + f"base_dir = {directory / 'base'}\nkickstart_file = {kickstart}\n"
        + f"hard_drive_0 = {drive}\nhard_drive_0_label = DH0\n"
        + "fullscreen = 0\ninitial_input_grab = 0\nautomatic_input_grab = 0\nvolume = 0\n"
    )
    log = directory / "fsuae.log"
    with log.open("w") as stream:
        process = subprocess.Popen([fsuae, config], stdout=stream, stderr=subprocess.STDOUT)
        try:
            deadline = time.monotonic() + 180
            while time.monotonic() < deadline:
                if (drive / "upstream-done.txt").exists():
                    break
                if process.poll() is not None:
                    raise RuntimeError(f"FS-UAE exited early: {log.read_text(errors='replace')[-2000:]}")
                time.sleep(0.5)
            else:
                raise TimeoutError("upstream test Hunk did not return to Shell")
            output = (drive / "upstream-result.txt").read_text(errors="replace")
            if args.list:
                print(f"listed {sum(': test' in line for line in output.splitlines())} tests")
            elif "test result: ok" not in output:
                raise RuntimeError(output[-3000:])
            print("\n".join(output.splitlines()[-12:]))
        finally:
            process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
