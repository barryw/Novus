"""Run a Rust upstream test Hunk on a disposable FS-UAE boot."""

import argparse
import os
import re
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

from fsuae_kick import kick

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("program", type=Path)
parser.add_argument("--cpu", choices=("68020", "68030", "68040", "68060"), default="68020")
parser.add_argument("--cpu-speed", choices=("real", "max"))
parser.add_argument("--filter")
parser.add_argument("--warp", action="store_true", help="run unthrottled; emulated timing is kept, wall time is not")
parser.add_argument("--from-test", help="resume isolated run at this exact test name")
parser.add_argument("--through-test", help="end isolated run at this exact test name, inclusive")
parser.add_argument("--list", action="store_true")
parser.add_argument("--list-all", action="store_true", help="print all listed target test names")
parser.add_argument("--list-ignored", action="store_true", help="list tests ignored on this target")
parser.add_argument("--isolate", action="store_true", help="run each matching unit test in a fresh Amiga process")
parser.add_argument("--reboot-every", type=int, default=0, metavar="N", help="reboot FS-UAE after every N isolated tests")
parser.add_argument("--should-panic", action="store_true", help="run should_panic tests; needs a panic=unwind test Hunk")
parser.add_argument("--fail-on-panic", action="store_true", help="stop when a test reports any panic")
parser.add_argument("--zorro-iii-memory", type=int, default=0, metavar="MIB")
parser.add_argument("--min-stack", type=int, default=0, metavar="BYTES", help="set RUST_MIN_STACK; AmigaOS threads default to 256 KiB")
parser.add_argument("--timeout", type=int, default=600, metavar="SECONDS", help="maximum seconds without test output or isolated-test completion")
parser.add_argument("--queue-handler-root", type=Path, help="AmigaOS disk root with C/Mount and L/Queue-Handler")
args = parser.parse_args()
should_panic = "" if args.should_panic else " --exclude-should-panic"
if args.list_ignored or args.list_all:
    args.list = True
if args.list and args.isolate:
    parser.error("--list and --isolate cannot be combined")
if args.from_test and not args.isolate:
    parser.error("--from-test requires --isolate")
if args.through_test and not args.isolate:
    parser.error("--through-test requires --isolate")
if args.reboot_every < 0 or (args.reboot_every and not args.isolate):
    parser.error("--reboot-every requires --isolate and a positive count")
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
socket_library = os.environ.get("NOVUS_BSDSOCKET")
if socket_library and not Path(socket_library).is_file():
    parser.error(f"bsdsocket.library missing: {socket_library}")
fsuae = Path(os.environ.get("FSUAE", "/Applications/FS-UAE.app/Contents/MacOS/fs-uae"))
kickstart = Path(os.environ.get("KICKSTART", str(Path.home() / "Documents/FS-UAE/Kickstarts/kicka1200.rom")))
if not fsuae.is_file() or not kickstart.is_file():
    parser.error("FS-UAE or A1200 Kickstart missing")

with tempfile.TemporaryDirectory() as directory:
    directory = Path(directory)
    drive = directory / "dh0"
    (drive / "S").mkdir(parents=True)
    shutil.copy2(args.program, drive / "testsuite")
    kick_line = kick(drive)
    if socket_library:
        (drive / "Libs").mkdir()
        shutil.copy2(socket_library, drive / "Libs/bsdsocket.library")
    if args.queue_handler_root:
        for name in ("C/Mount", "L/Queue-Handler"):
            (drive / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(args.queue_handler_root / name, drive / name)
        for name in ("C/Echo", "C/CD"):
            if (args.queue_handler_root / name).is_file():
                shutil.copy2(args.queue_handler_root / name, drive / name)
        (drive / "DEVS").mkdir()
        (drive / "DEVS/Mountlist").write_text(
            "PIPE: Handler = SYS:L/Queue-Handler\n"
            "      Priority = 5\n"
            "      StackSize = 3000\n"
            "      GlobVec = -1\n#\n"
        )
    config = directory / "test.fs-uae"
    config.write_text(
        (Path(__file__).with_name("fsuae-profiles") / f"{args.cpu}.fs-uae").read_text()
        + f"base_dir = {directory / 'base'}\nkickstart_file = {kickstart}\n"
        + (f"uae_cpu_speed = {args.cpu_speed}\n" if args.cpu_speed else "")
        + ("warp_mode = 1\n" if args.warp else "")
        + f"bsdsocket_library = {int(not socket_library)}\n"
        + f"hard_drive_0 = {drive}\nhard_drive_0_label = DH0\n"
        + (f"zorro_iii_memory = {args.zorro_iii_memory * 1024}\n" if args.zorro_iii_memory else "")
        + "fullscreen = 0\ninitial_input_grab = 0\nautomatic_input_grab = 0\nvolume = 0\n"
    )
    log = directory / "fsuae.log"

    def boot(commands: str, names: list[str] | None = None) -> tuple[int, int]:
        done = drive / "upstream-done.txt"
        done.unlink(missing_ok=True)
        if names:
            for pattern in ("upstream-progress-*.txt*", "upstream-result-*.txt*", "upstream-error-*.txt*"):
                for path in drive.glob(pattern):
                    path.unlink()
        (drive / "S/Startup-Sequence").write_text(
            "FailAt 200\n"
            + kick_line
            # Kickstart 3.2 already lists PIPE: and only needs L:Queue-Handler;
            # Mount then reports "already mounted", which is harmless.
            + ("SYS:C/Mount >NIL: PIPE: FROM SYS:DEVS/Mountlist\n" if args.queue_handler_root else "")
            + (f"Set RUST_MIN_STACK {args.min_stack}\n" if args.min_stack else "")
            + commands + "Echo finished >SYS:upstream-done.txt\n"
        )
        with log.open("w") as stream:
            process = subprocess.Popen([fsuae, config], stdout=stream, stderr=subprocess.STDOUT)
            completed = -1
            ignored = 0
            try:
                deadline = time.monotonic() + args.timeout
                last_output_size = 0
                output_path = drive / ("upstream-list.txt" if args.isolate else "upstream-result.txt")
                while time.monotonic() < deadline:
                    if not names and output_path.exists():
                        output_size = output_path.stat().st_size
                        if output_size > last_output_size:
                            last_output_size = output_size
                            deadline = time.monotonic() + args.timeout
                    if args.fail_on_panic:
                        index = completed + 1
                        error = drive / (f"upstream-error-{index}.txt" if names else "upstream-error.txt")
                        if error.exists() and "panicked at" in error.read_text(errors="replace"):
                            current = names[index] if names else "testsuite"
                            raise RuntimeError(f"{current} panicked:\n{error.read_text(errors='replace')[-3000:]}")
                    if names:
                        current_index = completed + 1
                        current_size = sum(
                            path.stat().st_size for path in (
                                drive / f"upstream-result-{current_index}.txt",
                                drive / f"upstream-error-{current_index}.txt",
                            ) if path.exists()
                        )
                        if current_size > last_output_size:
                            last_output_size = current_size
                            deadline = time.monotonic() + args.timeout
                        latest = completed
                        for index in range(completed + 1, len(names)):
                            if not (drive / f"upstream-progress-{index}.txt").exists():
                                break
                            output = (drive / f"upstream-result-{index}.txt").read_text(errors="replace")
                            error = (drive / f"upstream-error-{index}.txt").read_text(errors="replace")
                            if "test result: ok" not in output:
                                raise RuntimeError(f"{names[index]} failed:\n{output[-3000:]}\n{error[-3000:]}")
                            if "1 ignored" in output:
                                ignored += 1
                            elif "1 passed" not in output:
                                raise RuntimeError(f"{names[index]} did not run:\n{output[-3000:]}")
                            latest = index
                        if latest > completed:
                            completed = latest
                            last_output_size = 0
                            deadline = time.monotonic() + args.timeout
                            if (completed + 1) % 10 == 0 or completed + 1 == len(names):
                                print(f"isolated {completed + 1}/{len(names)}: {names[completed]}", flush=True)
                    if done.exists() and done.read_text(errors="replace").strip() == "finished":
                        break
                    if process.poll() is not None:
                        raise RuntimeError(f"FS-UAE exited early: {log.read_text(errors='replace')[-2000:]}")
                    time.sleep(0.5)
                else:
                    current = names[completed + 1] if names and completed + 1 < len(names) else "testsuite"
                    index = completed + 1
                    result = drive / (f"upstream-result-{index}.txt" if names else "upstream-result.txt")
                    error = drive / (f"upstream-error-{index}.txt" if names else "upstream-error.txt")
                    output = result.read_text(errors="replace")[-2000:] if result.exists() else "<not created>"
                    stderr = error.read_text(errors="replace")[-2000:] if error.exists() else "<not created>"
                    error = TimeoutError(
                        f"{current} did not return to Shell; output: {output}; error: {stderr}; "
                        f"FS-UAE log: {log.read_text(errors='replace')[-2000:]}"
                    )
                    error.progress = (completed + 1, ignored)
                    raise error
                if names and completed + 1 != len(names):
                    raise RuntimeError(f"only {completed + 1}/{len(names)} isolated tests completed")
                return completed + 1, ignored
            finally:
                process.terminate()
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()

    if args.isolate:
        boot(f"testsuite --list -Z unstable-options{should_panic} >SYS:upstream-list.txt *>SYS:upstream-error.txt\n")
        listing = (drive / "upstream-list.txt").read_text(errors="replace")
        names = [line.removesuffix(": test") for line in listing.splitlines() if line.endswith(": test")]
        if args.filter:
            names = [name for name in names if args.filter in name]
        if args.from_test:
            if args.from_test not in names:
                raise RuntimeError(f"test not listed: {args.from_test}")
            names = names[names.index(args.from_test):]
        if args.through_test:
            if args.through_test not in names:
                raise RuntimeError(f"test not listed after start: {args.through_test}")
            names = names[:names.index(args.through_test) + 1]
        if not names:
            raise RuntimeError(f"no tests match {args.filter!r}: {listing[-2000:]}")
        completed = ignored = 0
        batch_size = args.reboot_every or len(names)
        for start in range(0, len(names), batch_size):
            batch = names[start:start + batch_size]
            stalled = None
            while batch:
                commands = "".join(
                    f"testsuite --test-threads=1 --no-capture -Z unstable-options --report-time{should_panic} --exact {name} "
                    f">SYS:upstream-result-{index}.txt *>SYS:upstream-error-{index}.txt\n"
                    f"Echo finished >SYS:upstream-progress-{index}.txt\n"
                    for index, name in enumerate(batch)
                )
                try:
                    count, batch_ignored = boot(commands, batch)
                except TimeoutError as error:
                    # FS-UAE's directory drive sometimes stops answering, even for a Startup-Sequence
                    # of plain Echo redirects; hostdir-kick answers that, and this stays as a backstop.
                    # A stalled test gets one more boot; two stalls fail.
                    count, batch_ignored = error.progress
                    if batch[count] == stalled:
                        raise
                    stalled = batch[count]
                    print(f"stalled at {stalled}; booting again", flush=True)
                completed += count
                ignored += batch_ignored
                batch = batch[count:]
            if args.reboot_every:
                print(f"reboot batches: {completed}/{len(names)} tests completed", flush=True)
        print(f"isolated tests: {completed - ignored} passed; {ignored} ignored")
    else:
        options = " --list" if args.list else " --test-threads=1 --no-capture -Z unstable-options --report-time" + should_panic
        if args.list_all:
            options += " -Z unstable-options" + should_panic
        if args.list_ignored:
            options += " --ignored"
        if args.filter:
            options += f" {args.filter}"
        try:
            boot(f"testsuite{options} >SYS:upstream-result.txt *>SYS:upstream-error.txt\n")
        except TimeoutError as error:
            # See the isolated loop: one more boot for an FS-UAE stall.
            print(f"stalled, booting again: {str(error)[:200]}", flush=True)
            boot(f"testsuite{options} >SYS:upstream-result.txt *>SYS:upstream-error.txt\n")
        result = drive / "upstream-result.txt"
        output = result.read_text(errors="replace") if result.exists() else "<no test output>"
        error = drive / "upstream-error.txt"
        stderr = error.read_text(errors="replace") if error.exists() else "<no error output>"
        if args.list:
            count = sum(': test' in line for line in output.splitlines())
            if not count:
                raise RuntimeError(f"{output[-3000:]}\n{stderr[-3000:]}")
            print(f"listed {count} tests")
            if args.list_ignored or args.list_all:
                print(output)
        elif "test result: ok" not in output:
            raise RuntimeError(f"{output[-3000:]}\n{stderr[-3000:]}")
        if not (args.list_ignored or args.list_all):
            print("\n".join(output.splitlines()[-12:]))
