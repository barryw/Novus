"""Run rustdoc doctests on FS-UAE in three passes.

rustdoc starts one host process per doctest, and one emulator boot per doctest is too
slow. Set NOVUS_DOCTEST_DIR and use this script as the target runner twice:

  NOVUS_DOCTEST_MODE=collect  runner copies each doctest Hunk aside and reports success
  doctest-fsuae.py run        boots FS-UAE and runs every collected Hunk
  NOVUS_DOCTEST_MODE=replay   runner returns each Hunk's recorded exit code and output

Hunks are matched by content hash, so both rustdoc passes must build the same source.
Set RUSTDOCFLAGS="-Zunstable-options --merge-doctests=no": merged doctest binaries
hash differently on each build.
"""

import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from fsuae_kick import kick

store = Path(os.environ.get("NOVUS_DOCTEST_DIR", ""))
if not os.environ.get("NOVUS_DOCTEST_DIR"):
    sys.exit("NOVUS_DOCTEST_DIR is not set")
hunks, results = store / "hunks", store / "results"
BATCH = 100
TIMEOUT = int(os.environ.get("NOVUS_DOCTEST_TIMEOUT", "120"))


def digest(path: str) -> str:
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()[:24]


def run() -> None:
    fsuae = Path(os.environ.get("FSUAE", "/Applications/FS-UAE.app/Contents/MacOS/fs-uae"))
    kickstart = Path(os.environ.get("KICKSTART", str(Path.home() / "Documents/FS-UAE/Kickstarts/kicka1200.rom")))
    cpu = os.environ.get("NOVUS_CPU", "68040")
    results.mkdir(exist_ok=True)
    pending = sorted(path.name for path in hunks.iterdir() if not (results / f"{path.name}.rc").exists())
    print(f"{len(pending)} doctest Hunks to run", flush=True)
    while pending:
        batch, skip = pending[:BATCH], 0
        with tempfile.TemporaryDirectory() as directory:
            directory = Path(directory)
            drive = directory / "dh0"
            (drive / "S").mkdir(parents=True)
            for index, name in enumerate(batch):
                shutil.copy2(hunks / name, drive / f"d{index}")
            # NOVUS_DOCTEST_SETUP: extra Shell lines, for example "Stack 400000".
            setup = os.environ.get("NOVUS_DOCTEST_SETUP", "")
            (drive / "S/Startup-Sequence").write_text("FailAt 200\n" + kick(drive) + (setup + "\n" if setup else "") + "".join(
                f"d{index} <NIL: >SYS:o{index} *>SYS:e{index}\nEcho >SYS:r{index} $RC\n" for index in range(len(batch))
            ))
            config = directory / "test.fs-uae"
            config.write_text(
                (Path(__file__).with_name("fsuae-profiles") / f"{cpu}.fs-uae").read_text()
                + f"base_dir = {directory / 'base'}\nkickstart_file = {kickstart}\n"
                + ("uae_cpu_speed = max\n" if cpu != "68020" else "warp_mode = 1\n")
                + f"hard_drive_0 = {drive}\nhard_drive_0_label = DH0\nzorro_iii_memory = {128 * 1024}\n"
                + "fullscreen = 0\ninitial_input_grab = 0\nautomatic_input_grab = 0\nvolume = 0\n"
            )
            with (directory / "fsuae.log").open("w") as log:
                process = subprocess.Popen([fsuae, config], stdout=log, stderr=subprocess.STDOUT)
            try:
                done, deadline = 0, time.monotonic() + TIMEOUT
                while done < len(batch) and time.monotonic() < deadline and process.poll() is None:
                    time.sleep(0.5)
                    while done < len(batch) and (drive / f"r{done}").exists() and (drive / f"r{done}").stat().st_size:
                        done += 1
                        deadline = time.monotonic() + TIMEOUT
            finally:
                process.kill()
                process.wait()

            def text(prefix: str, index: int) -> str:
                path = drive / f"{prefix}{index}"
                return path.read_text(errors="replace") if path.exists() else ""

            for index in range(done):
                (results / f"{batch[index]}.out").write_text(text("o", index))
                (results / f"{batch[index]}.err").write_text(text("e", index))
                (results / f"{batch[index]}.rc").write_text(text("r", index).strip())
            if done < len(batch):
                # The Hunk at `done` hung or stopped the machine; record it and go on.
                (results / f"{batch[done]}.out").write_text(text("o", done))
                (results / f"{batch[done]}.err").write_text(text("e", done) + "\ndid not return to Shell\n")
                (results / f"{batch[done]}.rc").write_text("hang")
                skip = 1
            pending = pending[done + skip:]
            print(f"{len(pending)} left", flush=True)


if len(sys.argv) == 2 and sys.argv[1] == "run":
    run()
elif os.environ.get("NOVUS_DOCTEST_MODE") == "collect":
    hunks.mkdir(parents=True, exist_ok=True)
    shutil.copy2(sys.argv[1], hunks / digest(sys.argv[1]))
elif os.environ.get("NOVUS_DOCTEST_MODE") == "replay":
    name = digest(sys.argv[1])
    try:
        code = (results / f"{name}.rc").read_text()
    except FileNotFoundError:
        sys.exit(f"no recorded FS-UAE result for doctest Hunk {name}")
    sys.stdout.write((results / f"{name}.out").read_text())
    sys.stderr.write((results / f"{name}.err").read_text())
    sys.exit(int(code) if code.lstrip("-").isdigit() else 124)
else:
    sys.exit(__doc__)
