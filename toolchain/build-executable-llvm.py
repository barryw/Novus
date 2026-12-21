#!/usr/bin/env python3
"""Build a Rust Shell, Workbench, commodity, or DOS handler executable with LLVM."""

import argparse
import filecmp
import os
import platform
import re
import shutil
import subprocess
from pathlib import Path
from runpy import run_path
from tempfile import TemporaryDirectory


ROOT = Path(__file__).resolve().parent
HOST, _ = run_path(str(ROOT / "build-toolchain.py"))["host_spec"](
    platform.system(), platform.machine()
)
RUST = ROOT / "dist" / HOST / "rust/bin"
LLVM = ROOT / "dist" / HOST / "llvm/bin"
CRATES = ROOT / "crates"
DRIVER = ROOT / "amiga-link/target" / HOST / "release/amiga-link"
fingerprint_rustflags = run_path(str(ROOT / "stdlib_cache.py"))["fingerprint_rustflags"]
verify_packaged_source = run_path(str(ROOT / "stdlib_cache.py"))["verify_packaged_source"]


def build(kind: str, package: str, project_dir: Path | None = None,
          bin_name: str | None = None) -> Path:
    if kind not in ("cli", "workbench", "commodity", "handler"):
        raise ValueError(f"unsupported LLVM executable type: {kind}")
    if not re.fullmatch(r"[a-z][a-z0-9-]*", package):
        raise ValueError(f"invalid package name: {package}")
    if bin_name is not None and not re.fullmatch(r"[A-Za-z][A-Za-z0-9_-]*", bin_name):
        raise ValueError(f"invalid binary name: {bin_name}")
    executable = bin_name or package
    project = Path(project_dir).resolve() if project_dir is not None else None
    if not ((project / "Cargo.toml").is_file() if project is not None else
            any((CRATES / directory / package / "Cargo.toml").is_file()
                for directory in ("projects", "tests"))):
        raise FileNotFoundError(f"project not found: {package}")
    ndk = os.environ.get("AMIGA_NDK")
    if not ndk or not Path(ndk).is_dir():
        raise ValueError("AMIGA_NDK must point to installed Amiga NDK")
    for tool in (RUST / "cargo", RUST / "rustc", LLVM / "llvm-mc",
                 LLVM / "ld.lld", LLVM / "llvm-amiga-hunk"):
        if not tool.is_file():
            raise FileNotFoundError(f"tool missing: {tool}")

    environment = os.environ.copy()
    environment["RUSTC"] = str(RUST / "rustc")
    if project is not None:
        environment.setdefault("CARGO_TARGET_DIR", str(CRATES / "target"))
        environment.setdefault("CARGO_PROFILE_RELEASE_PANIC", "abort")
        environment.setdefault("CARGO_PROFILE_RELEASE_OPT_LEVEL", "s")
        environment.setdefault("CARGO_PROFILE_RELEASE_LTO", "true")
        environment.setdefault("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1")
    packaged_library = RUST.parent / "lib/rustlib/src/rust/library"
    verify_packaged_source(ROOT / "rust/library", packaged_library)
    driver_environment = environment.copy()
    driver_environment.pop("CARGO_TARGET_DIR", None)
    fingerprint_rustflags(driver_environment, packaged_library, (RUST / "rustc", RUST / "cargo"), host=True)
    subprocess.run([RUST / "cargo", "build", "--release", "--target", HOST],
                   cwd=ROOT / "amiga-link", env=driver_environment, check=True)
    environment["CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_LINKER"] = str(DRIVER)
    environment["NOVUS_LLVM_BIN"] = str(LLVM)
    fingerprint_rustflags(environment, packaged_library,
                          (RUST / "rustc", LLVM / "llvm-mc", LLVM / "ld.lld",
                           LLVM / "llvm-amiga-hunk", DRIVER))
    target_dir = CRATES / environment.get("CARGO_TARGET_DIR", "target")
    symbols = target_dir / "m68020-unknown-amigaos/release" / f"{executable}.sym"
    environment["NOVUS_SYMBOL_OUTPUT"] = str(symbols)
    command = [RUST / "cargo"]
    selection = ["-p", package]
    if project is not None:
        selection += ["--manifest-path", str(project / "Cargo.toml")]
    target = [*selection, "--bin", executable]
    if kind == "handler":
        command.extend(["rustc", "--release", *target,
                        "--", "-C", "link-arg=--handler"])
    else:
        command.extend(["build", "--release", *target])
    subprocess.run(command, cwd=CRATES, env=environment, check=True)
    output = symbols.with_suffix("")
    stack = symbols.with_suffix(".stack")
    if not (symbols.is_file() and stack.is_file()):
        # Cargo tracks the Hunk alone. Recover its sidecars without cleaning sibling binaries.
        with TemporaryDirectory(prefix="novus-relink-") as directory:
            rebuilt = Path(directory) / output.relative_to(target_dir)
            recovery = dict(environment, CARGO_TARGET_DIR=directory,
                            NOVUS_SYMBOL_OUTPUT=str(rebuilt.with_suffix(".sym")))
            subprocess.run(command, cwd=CRATES, env=recovery, check=True)
            if not filecmp.cmp(output, rebuilt, shallow=False):
                raise ValueError(f"rebuilt Hunk differs from cached executable: {output}")
            for sidecar in (symbols, stack):
                shutil.copyfile(rebuilt.with_suffix(sidecar.suffix), sidecar)
    if not output.is_file() or output.read_bytes()[:4] != b"\0\0\3\xf3":
        raise ValueError(f"linked Hunk missing: {output}")
    if os.name != "nt" and not os.access(output, os.X_OK):
        raise ValueError(f"linked Hunk is not executable: {output}")
    if kind in ("workbench", "commodity"):
        # The icon's tool types are the defaults of the program's #[derive(ToolTypes)] structs.
        subprocess.run([DRIVER, "icon", "tool", f"{output}.info", output], check=True)
    if kind == "handler":
        shutil.copy2(output, output.with_suffix(".handler"))
        install_handler(output)
        return output.with_suffix(".handler")
    return output


def install_handler(output: Path) -> None:
    """Writes <package>-install/L/<package> and DEVS/DOSDrivers/<DEVICE> (+ .info)
    from the mount file #[amiga_handler] embeds; handlers without one get none."""
    data = output.read_bytes()
    marker = b"NOVUS_HANDLER_V1\0"
    if data.count(marker) == 0:
        return
    if data.count(marker) > 1:
        raise ValueError("more than one #[amiga_handler] in one program")
    fields = data[data.index(marker) + len(marker):].split(b"\0", 3)
    if len(fields) < 4:
        raise ValueError("handler mount manifest truncated")
    device, package, mount = (field.decode("ascii") for field in fields[:3])
    if package != output.name:
        raise ValueError(f"handler manifest names {package}, not {output.name}")
    install = output.parent / f"{package}-install"
    shutil.rmtree(install, ignore_errors=True)
    drivers = install / "DEVS/DOSDrivers"
    drivers.mkdir(parents=True)
    (install / "L").mkdir()
    shutil.copy2(output, install / "L" / package)
    (drivers / device).write_bytes(mount.encode("ascii"))
    subprocess.run([DRIVER, "icon", "project", drivers / f"{device}.info", "C:Mount"], check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=("cli", "workbench", "commodity", "handler"))
    parser.add_argument("package")
    parser.add_argument("--bin", help="Cargo binary target (defaults to package name)")
    parser.add_argument("--project-dir", type=Path,
                        help="build an executable crate outside the Novus workspace")
    args = parser.parse_args()
    try:
        print(build(args.kind, args.package, args.project_dir, args.bin))
    except (FileNotFoundError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"novus executable build: {error}\n")
