"""Run LLVM-linked Rust Shell starter on disposable AmigaOS boot."""

import os
import platform
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from runpy import run_path


root = Path(__file__).resolve().parents[1]
package = next((arg.split("=", 1)[1] for arg in sys.argv[1:]
                if arg.startswith("--package=")), "cli-stub")
mode = next((arg.split("=", 1)[1] for arg in sys.argv[1:]
             if arg.startswith("--mode=")), "default")
cpu = os.environ.get("NOVUS_CPU", "68020")
if cpu not in ("68020", "68030", "68040", "68060"):
    raise ValueError(f"unsupported FS-UAE CPU: {cpu}")
if package not in ("cli-stub", "stdcheck", "threadcheck"):
    raise ValueError("Shell smoke supports cli-stub, stdcheck, or threadcheck")
if mode not in ("default", "backtrace", "thread-stress", "simd", "unwind", "core", "memory", "command", "command-missing", "output", "pipe-probe", "instant-clock", "bare-sleep", "time-worker-first", "spawn", "spawn-detach", "path-search", "resident", "np-exit", "np-seg", "network", "network-absent", "temp-dir-present") or (mode != "default" and package != "stdcheck"):
    raise ValueError("command, spawn, and network modes require stdcheck")
program = Path(os.environ.get("NOVUS_PROGRAM", str(
    root / "crates/target/m68020-unknown-amigaos/release" / package)))
fsuae = Path(os.environ.get("FSUAE", "/Applications/FS-UAE.app/Contents/MacOS/fs-uae"))
kickstart = Path(os.environ.get("KICKSTART", str(Path.home() / "Documents/FS-UAE/Kickstarts/kicka1200.rom")))
if not program.is_file() or not fsuae.is_file() or not kickstart.is_file():
    raise FileNotFoundError("build cli-stub first and provide FS-UAE with A1200 Kickstart")


def assemble(source, hunk):
    """Assembles a standalone smoke/*.s program into the Amiga Hunk file `hunk`."""
    host, _ = run_path(str(root / "build-toolchain.py"))["host_spec"](
        platform.system(), platform.machine())
    llvm = root / "dist" / host / "llvm/bin"
    obj, elf = hunk.with_suffix(".o"), hunk.with_suffix(".elf")
    subprocess.run([llvm / "llvm-mc", "-triple=m68k", "-mcpu=M68020",
                    "-filetype=obj", "-o", obj, Path(__file__).with_name(source)], check=True)
    subprocess.run([llvm / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                    "--gc-sections", "-T", root / "amiga-link/amiga.ld",
                    "-o", elf, obj], check=True)
    subprocess.run([llvm / "llvm-amiga-hunk", elf, hunk], check=True)


with tempfile.TemporaryDirectory() as directory:
    directory = Path(directory)
    drive = directory / "dh0"
    (drive / "S").mkdir(parents=True)
    (drive / package).write_bytes(program.read_bytes())
    # FS-UAE can leave a packet to the drive unanswered until another one completes
    # (OS_DEFECTS.md, "In the emulator"); hostdir-kick sends one a second. NOVUS_NO_KICK=1 leaves it out.
    kick = os.environ.get("NOVUS_NO_KICK") != "1"
    if kick:
        assemble("hostdir-kick.s", directory / "hostdir-kick")
        (drive / "hostdir-kick").write_bytes((directory / "hostdir-kick").read_bytes())
    if mode == "backtrace":
        # Backtrace names come from the linker's symbol file beside the program.
        (drive / f"{package}.sym").write_bytes(Path(f"{program}.sym").read_bytes())
    if mode == "path-search":
        (drive / "PathBin").mkdir()
        (drive / "PathBin/std-path-child").write_bytes(program.read_bytes())
    if mode == "resident":
        assemble("resident-command.s", directory / "resident-fixture")
        (drive / "resident-fixture").write_bytes((directory / "resident-fixture").read_bytes())
    socket_library = os.environ.get("NOVUS_BSDSOCKET") if mode != "network-absent" else None
    if socket_library:
        (drive / "Libs").mkdir()
        (drive / "Libs/bsdsocket.library").write_bytes(Path(socket_library).read_bytes())
    locale_library = os.environ.get("NOVUS_LOCALE_LIBRARY")
    if locale_library:
        (drive / "Libs").mkdir(exist_ok=True)
        (drive / "Libs/locale.library").write_bytes(Path(locale_library).read_bytes())
    extra_drive = ""
    if mode == 'pipe-probe':
        if not os.environ.get('NOVUS_QUEUE_HANDLER') or not os.environ.get('NOVUS_AMIGA_ASSIGN'):
            raise ValueError('pipe-probe needs NOVUS_QUEUE_HANDLER and NOVUS_AMIGA_ASSIGN from AmigaOS 3.2 ADFs')
        (drive / 'L').mkdir()
        (drive / 'L/Queue-Handler').write_bytes(Path(os.environ['NOVUS_QUEUE_HANDLER']).read_bytes())
        (drive / 'Assign').write_bytes(Path(os.environ['NOVUS_AMIGA_ASSIGN']).read_bytes())
    if mode == 'temp-dir-present':
        (directory / 'temp').mkdir()
        extra_drive = f"hard_drive_1 = {directory / 'temp'}\nhard_drive_1_label = T\n"
    arguments = {'stdcheck': ' --novus-check backtrace' if mode == 'backtrace' else
                 ' --novus-check thread-stress' if mode == 'thread-stress' else
                 ' --novus-check simd' if mode == 'simd' else
                 ' --novus-check unwind' if mode == 'unwind' else
                 ' --novus-check core' if mode == 'core' else
                 ' --novus-check memory' if mode == 'memory' else
                 ' --novus-command-check' if mode == 'command' else
                 ' --novus-command-missing-check' if mode == 'command-missing' else
                 ' --novus-output-check' if mode == 'output' else
                 ' --novus-pipe-probe' if mode == 'pipe-probe' else
                 ' --novus-instant-clock-check' if mode == 'instant-clock' else
                 ' --novus-bare-sleep-check' if mode == 'bare-sleep' else
                 ' --novus-check time-worker-first' if mode == 'time-worker-first' else
                 ' --novus-spawn-check' if mode == 'spawn' else
                 ' --novus-spawn-detach-check' if mode == 'spawn-detach' else
                 ' --novus-path-search-check' if mode == 'path-search' else
                 ' --novus-resident-check' if mode == 'resident' else
                 ' --novus-np-exit-check' if mode == 'np-exit' else
                 ' --novus-np-seg-check' if mode == 'np-seg' else
                 ' --novus-network-check' if mode.startswith('network') else ' one "two words"',
                 'threadcheck': ' SYS:thread-result.txt'}.get(package, "")
    (drive / "S/Startup-Sequence").write_text(
        ("Run >NIL: hostdir-kick\n" if kick else "")
        + ("Assign L: DH0:L\n" if mode == 'pipe-probe' else "")
        +
        ("Path DH0:PathBin ADD\n" if mode == 'path-search' else "")
        + ("Resident novus-resident DH0:resident-fixture ADD FORCE\n" if mode == 'resident' else "")
        + f"{package}{arguments} >SYS:cli-result.txt\n"
        + ("stdcheck --novus-spawn-marker-check >SYS:cli-result2.txt\n"
           if mode == 'spawn-detach' else ""))
    config = directory / "test.fs-uae"
    config.write_text(
        # NOVUS_PROFILE=a3000 with KICKSTART set to a 2.04 ROM tests the oldest supported OS.
        (Path(__file__).with_name("fsuae-profiles") / f"{os.environ.get('NOVUS_PROFILE', cpu)}.fs-uae").read_text()
        + f"base_dir = {directory / 'base'}\nkickstart_file = {kickstart}\n"
        f"bsdsocket_library = {int(mode != 'network-absent' and not socket_library)}\n"
        f"hard_drive_0 = {drive}\nhard_drive_0_label = DH0\n"
        f"fullscreen = 0\n{extra_drive}"
        "initial_input_grab = 0\nautomatic_input_grab = 0\nvolume = 0\n"
        + ("warp_mode = 1\n" if os.environ.get("NOVUS_WARP") else "")
    )
    log = directory / "fsuae.log"
    with log.open("w") as stream:
        process = subprocess.Popen([fsuae, config], stdout=stream, stderr=subprocess.STDOUT)
        try:
            deadline = time.monotonic() + 90
            last_output_size = 0
            result_name = {'stdcheck': 'std-result.txt',
                           'threadcheck': 'thread-result.txt'}.get(package, 'cli-result.txt')
            result = drive / result_name
            expected = {'stdcheck': 'PASS backtrace' if mode == 'backtrace' else
                        'PASS thread-stress' if mode == 'thread-stress' else
                        'PASS simd' if mode == 'simd' else
                        'PASS unwind' if mode == 'unwind' else
                        'PASS core' if mode == 'core' else
                        'PASS memory' if mode == 'memory' else
                        'PASS command' if mode == 'command' else
                        'PASS command missing' if mode == 'command-missing' else
                        'PASS command output' if mode == 'output' else
                        'PASS pipe handler and std pipe' if mode == 'pipe-probe' else
                        'PASS instant clock' if mode == 'instant-clock' else
                        'PASS bare task sleep, timeout, and notify' if mode == 'bare-sleep' else
                        'PASS time worker first' if mode == 'time-worker-first' else
                        'PASS spawn' if mode == 'spawn' else
                        'PASS spawn detached' if mode == 'spawn-detach' else
                        'PASS path search' if mode == 'path-search' else
                        'PASS resident command' if mode == 'resident' else
                        'PASS NP_ExitCode' if mode == 'np-exit' else
                        'PASS NP_Seglist' if mode == 'np-seg' else
                        ('PASS network present' if mode == 'network' else 'PASS network absent')
                        if mode.startswith('network') else 'PASS 8 runtime checks',
                        'threadcheck': 'PASS 13 thread checks'}.get(package, 'Hello from AmigaOS CLI')
            while time.monotonic() < deadline:
                shell_output = drive / 'cli-result.txt'
                if shell_output.exists():
                    output_size = shell_output.stat().st_size
                    if output_size > last_output_size:
                        last_output_size = output_size
                        deadline = time.monotonic() + 90
                if result.exists():
                    output = result.read_text(errors="replace")
                    if expected in output:
                        time.sleep(2)
                        output = result.read_text(errors="replace")
                        if "Stack overflow" in output:
                            raise RuntimeError(output.strip())
                        if mode in ('backtrace', 'memory'):
                            print((drive / 'cli-result.txt').read_text(errors='replace'))
                        if package == 'stdcheck' and mode in ('default', 'temp-dir-present'):
                            selected = 'T:' if mode == 'temp-dir-present' else 'RAM:'
                            shell_output = (drive / 'cli-result.txt').read_text(errors='replace')
                            if f'env temp dir: {selected}' not in shell_output:
                                raise RuntimeError(f'wrong temp directory: {shell_output}')
                            offset = next((line for line in shell_output.splitlines()
                                           if line.startswith('time: GMT offset')), None)
                            if locale_library and offset is None:
                                raise RuntimeError('locale library was not used')
                            print(offset or 'time: locale unavailable')
                            if locale_library:
                                stamp = next((line for line in shell_output.splitlines()
                                              if line.startswith('time: Unix ')), None)
                                if stamp is None or abs(int(stamp.rsplit(' ', 1)[1]) - time.time()) > 120:
                                    raise RuntimeError(f'wrong UTC clock: {stamp}')
                                print(stamp)
                        print(f"PASS LLVM Rust std {package} in FS-UAE")
                        break
                    if "FAIL" in output:
                        shell_output = drive / 'cli-result.txt'
                        raise RuntimeError(
                            f"{output.strip()}; Shell output: {shell_output.read_text(errors='replace') if shell_output.exists() else '<missing>'}"
                        )
                if process.poll() is not None:
                    raise RuntimeError(f"FS-UAE exited {process.returncode}: {log.read_text()[-1500:]}")
                time.sleep(1)
            else:
                shell_output = drive / 'cli-result.txt'
                raise TimeoutError(
                    f"Shell result missing; Shell output: {shell_output.read_text(errors='replace') if shell_output.exists() else '<missing>'}; "
                    f"drive files: {[path.name for path in drive.iterdir()]}; log: {log.read_text()[-1500:]}"
                )
        finally:
            process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
