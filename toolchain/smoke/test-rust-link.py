import os
import platform
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path
from runpy import run_path


root = Path(__file__).resolve().parents[1]
host_spec = run_path(str(root / "build-toolchain.py"))["host_spec"]
host, _ = host_spec(platform.system(), platform.machine())
cpu = next((argument.split("=", 1)[1] for argument in sys.argv[1:]
            if argument.startswith("--cpu=")), "M68020")
if cpu not in ("M68020", "M68030", "M68040", "M68060"):
    raise ValueError(f"unsupported M68k CPU: {cpu}")
llvm_bin = root / "dist" / host / "llvm/bin"
rust_bin = root / "dist" / host / "rust/bin"
suffix = ".exe" if platform.system() == "Windows" else ""
project = Path(__file__).with_name("no-std")
target_dir = project / "target" / cpu.lower()
env = os.environ.copy()
env["CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUSTFLAGS"] = (
    f"-C target-cpu={cpu} -C target-feature=-isa-68881,-isa-68882"
)
env["CARGO_TARGET_DIR"] = str(target_dir)
if (rust_bin / f"cargo{suffix}").exists():
    cargo = [str(rust_bin / f"cargo{suffix}")]
    env["RUSTC"] = str(rust_bin / f"rustc{suffix}")
    rustc = [env["RUSTC"]]
else:
    cargo = ["rustup", "run", "nightly-2026-11-20", "cargo"]
    rustc = ["rustup", "run", "nightly-2026-11-20", "rustc"]
if cpu in ("M68040", "M68060"):
    features = subprocess.run(
        [*rustc, "--target", "m68020-unknown-amigaos",
         "-C", f"target-cpu={cpu}", "-C", "target-feature=-isa-68881,-isa-68882",
         "--print", "cfg"], check=True, capture_output=True, text=True,
    ).stdout
    integer_feature = f"isa-{cpu[1:]}"
    assert f'target_feature="{integer_feature}"' in features
    assert 'target_feature="isa-68881"' not in features
build = subprocess.run([*cargo, "build", "--release"], cwd=project, env=env,
                       capture_output=True, text=True)
if build.returncode or "not a recognized processor" in build.stderr:
    raise RuntimeError(build.stderr)
assembly = subprocess.run([*cargo, "rustc", "--release", "--lib", "--", "--emit=asm"],
                          cwd=project, env=env, check=True, capture_output=True, text=True)
assembly_files = list((target_dir / "m68020-unknown-amigaos/release/build/novus-no-std-smoke").glob(
    "*/out/novus_no_std_smoke-*.s"
))
assert assembly_files, assembly.stderr
wide = max(assembly_files, key=lambda path: path.stat().st_mtime_ns).read_text().split(
    "novus_mul64:", 1,
)[1].split(".Lfunc_end", 1)[0]
if cpu == "M68060":
    assert "__muldi3" in wide and not any(
        ":" in line and "mul" in line for line in wide.splitlines()
    ), wide
else:
    assert "mulu.l" in wide and "__muldi3" not in wide, wide

with tempfile.TemporaryDirectory() as temporary:
    temporary = Path(temporary)
    obj = temporary / "start.o"
    c_obj = temporary / "interop-f128.o"
    elf = temporary / "program.elf"
    hunk = temporary / "program"
    # The startup library programs link, for `__amiga_stack_probe`.
    alib_obj = temporary / "alib.o"
    subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", f"-mcpu={cpu}",
                    "-filetype=obj", "-o", obj, project / "start.s"], check=True)
    subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", f"-mcpu={cpu}",
                    "-filetype=obj", "-o", alib_obj,
                    root / "amiga-link/src/alib-llvm.s"], check=True)
    subprocess.run([llvm_bin / "clang", "-target", "m68k-unknown-amigaos",
                    f"-mcpu={cpu.removeprefix('M')}", "-O2", "-ffreestanding",
                    "-fno-builtin", "-nostdlib", "-c", project / "interop-f128.c",
                    "-o", c_obj], check=True)
    subprocess.run([llvm_bin / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                    "--gc-sections", "-T", root / "amiga-link/amiga.ld", "-o", elf,
                    obj, alib_obj, c_obj, target_dir / "m68020-unknown-amigaos/release/libnovus_no_std_smoke.a"],
                   check=True)
    subprocess.run([llvm_bin / "llvm-amiga-hunk", elf, hunk], check=True)
    data = hunk.read_bytes()
    assert struct.unpack_from(">I", data)[0] == 0x3F3
    if "--vamos" in sys.argv[1:]:
        if cpu not in ("M68020", "M68040"):
            raise RuntimeError(f"vamos cannot validate {cpu}; use native hardware")
        if not shutil.which("vamos"):
            raise RuntimeError("vamos is required for --vamos")
        subprocess.run(["vamos", "-C", cpu.removeprefix("M"), "--vols-base-dir", temporary / "vamos-vols", hunk], check=True)
    print(f"PASS {cpu} Rust to Amiga Hunk via LLVM ({len(data)} bytes)")
