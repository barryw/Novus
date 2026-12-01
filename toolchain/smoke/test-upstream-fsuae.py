"""Run a Rust upstream test Hunk on a disposable FS-UAE boot."""

import argparse
import os
import re
import shutil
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
parser.add_argument("--zorro-iii-memory", type=int, default=0, metavar="MIB")
parser.add_argument("--timeout", type=int, default=600, metavar="SECONDS")
parser.add_argument("--queue-handler-root", type=Path, help="AmigaOS disk root with C/Mount and L/Queue-Handler")
args = parser.parse_args()
if args.zorro_iii_memory < 0:
    parser.error("zorro iii memory must be nonnegative")
if args.timeout <= 0:
    parser.error("timeout must be positive")
if args.filter and not re.fullmatch(r"[A-Za-z0-9_:]+", args.filter):
    parser.error("filter must be a Rust test name")
if not args.program.is_file():
    parser.error(f"test Hunk missing: {args.program}")
if args.queue_handler_root and not all(
    (args.queue_handler_root / name).is_file() for name in ("C/Mount", "L/Queue-Handler")
):
    parser.error("queue handler root must contain C/Mount and L/Queue-Handler")
fsuae = Path(os.environ.get("FSUAE", "/Applications/FS-UAE.app/Contents/MacOS/fs-uae"))
kickstart = Path(os.environ.get("KICKSTART", str(Path.home() / "Documents/FS-UAE/Kickstarts/kicka1200.rom")))
if not fsuae.is_file() or not kickstart.is_file():
    parser.error("FS-UAE or A1200 Kickstart missing")

with tempfile.TemporaryDirectory() as directory:
    directory = Path(directory)
    drive = directory / "dh0"
    (drive / "S").mkdir(parents=True)
    shutil.copy2(args.program, drive / "testsuite")
    if args.queue_handler_root:
        for name in ("C/Mount", "L/Queue-Handler"):
            (drive / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(args.queue_handler_root / name, drive / name)
        (drive / "DEVS").mkdir()
        (drive / "DEVS/Mountlist").write_text(
            "PIPE: Handler = SYS:L/Queue-Handler\n"
            "      Priority = 5\n"
            "      StackSize = 3000\n"
            "      GlobVec = -1\n#\n"
        )
    options = " --list" if args.list else " --test-threads=1 --no-capture -Z unstable-options --exclude-should-panic"
    if args.filter:
        options += f" {args.filter}"
    (drive / "S/Startup-Sequence").write_text(
        "FailAt 200\n"
        + ("SYS:C/Mount PIPE: FROM SYS:DEVS/Mountlist\n" if args.queue_handler_root else "")
        + f"testsuite{options} >SYS:upstream-result.txt *>SYS:upstream-error.txt\n"
        "Echo finished >SYS:upstream-done.txt\n"
    )
    config = directory / "test.fs-uae"
    config.write_text(
        (Path(__file__).with_name("fsuae-profiles") / f"{args.cpu}.fs-uae").read_text()
        + f"base_dir = {directory / 'base'}\nkickstart_file = {kickstart}\n"
        + f"hard_drive_0 = {drive}\nhard_drive_0_label = DH0\n"
        + (f"zorro_iii_memory = {args.zorro_iii_memory * 1024}\n" if args.zorro_iii_memory else "")
        + "fullscreen = 0\ninitial_input_grab = 0\nautomatic_input_grab = 0\nvolume = 0\n"
    )
    log = directory / "fsuae.log"
    with log.open("w") as stream:
        process = subprocess.Popen([fsuae, config], stdout=stream, stderr=subprocess.STDOUT)
        try:
            deadline = time.monotonic() + args.timeout
            while time.monotonic() < deadline:
                if (drive / "upstream-done.txt").exists():
                    break
                if process.poll() is not None:
                    raise RuntimeError(f"FS-UAE exited early: {log.read_text(errors='replace')[-2000:]}")
                time.sleep(0.5)
            else:
                result = drive / "upstream-result.txt"
                output = result.read_text(errors="replace")[-2000:] if result.exists() else "<not created>"
                error = drive / "upstream-error.txt"
                stderr = error.read_text(errors="replace")[-2000:] if error.exists() else "<not created>"
                raise TimeoutError(
                    f"upstream test Hunk did not return to Shell; output: {output}; error: {stderr}; "
                    f"FS-UAE log: {log.read_text(errors='replace')[-2000:]}"
                )
            result = drive / "upstream-result.txt"
            output = result.read_text(errors="replace") if result.exists() else "<no test output>"
            error = drive / "upstream-error.txt"
            stderr = error.read_text(errors="replace") if error.exists() else "<no error output>"
            if args.list:
                count = sum(': test' in line for line in output.splitlines())
                if not count:
                    raise RuntimeError(f"{output[-3000:]}\n{stderr[-3000:]}")
                print(f"listed {count} tests")
            elif "test result: ok" not in output:
                raise RuntimeError(f"{output[-3000:]}\n{stderr[-3000:]}")
            print("\n".join(output.splitlines()[-12:]))
        finally:
            process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
