#!/usr/bin/env python3
"""Build separate host LLVM and Rust compiler artifacts from vendored source."""

import argparse
import platform
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parent


def host_spec(system: str, machine: str) -> tuple[str, str]:
    arch = machine.lower()
    if arch in ("arm64", "aarch64"):
        rust_arch, llvm_arch = "aarch64", "AArch64"
    elif arch in ("x86_64", "amd64"):
        rust_arch, llvm_arch = "x86_64", "X86"
    else:
        raise ValueError(f"unsupported host architecture: {machine}")

    os_part = {
        "Darwin": "apple-darwin",
        "Linux": "unknown-linux-gnu",
        "Windows": "pc-windows-msvc",
    }.get(system)
    if os_part is None:
        raise ValueError(f"unsupported host OS: {system}")
    return f"{rust_arch}-{os_part}", llvm_arch


def run(command: list[str], cwd: Path | None = None) -> None:
    print("+", " ".join(command), flush=True)
    subprocess.run(command, cwd=cwd, check=True)


def install_rust(stage1: Path, tools: list[Path], library: Path, output: Path) -> None:
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as temporary:
        temporary = Path(temporary)
        candidate = temporary / "rust"
        backup = temporary / "previous"
        shutil.copytree(stage1, candidate, symlinks=True)
        rust_source = candidate / "lib/rustlib/src/rust"
        if rust_source.is_symlink():
            rust_source.unlink()
        elif rust_source.exists():
            shutil.rmtree(rust_source)
        rust_source.mkdir(parents=True)
        shutil.copytree(library, rust_source / "library")
        for tool in tools:
            shutil.copy2(tool, candidate / "bin" / tool.name)
        if output.exists():
            output.rename(backup)
        try:
            candidate.rename(output)
        except OSError:
            if backup.exists():
                backup.rename(output)
            raise


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("component", choices=("llvm", "rust"))
    parser.add_argument("--jobs", type=int, default=0, help="parallel build jobs; 0 uses build tool default")
    args = parser.parse_args()

    host, llvm_arch = host_spec(platform.system(), platform.machine())
    build_root = ROOT / "build" / host
    output_root = ROOT / "dist" / host
    llvm_prefix = output_root / "llvm"
    llvm_config = llvm_prefix / "bin" / ("llvm-config.exe" if platform.system() == "Windows" else "llvm-config")

    if args.component == "llvm":
        llvm_build = build_root / "llvm"
        # Pin the macOS major version: the default target is the exact host version,
        # so a point update would invalidate the build tree's precompiled headers.
        deployment = ([f"-DCMAKE_OSX_DEPLOYMENT_TARGET={platform.mac_ver()[0].split('.')[0]}.0"]
                      if platform.system() == "Darwin" else [])
        run([
            "cmake", "-S", str(ROOT / "rust/src/llvm-project/llvm"), "-B", str(llvm_build),
            "-G", "Ninja", "-DCMAKE_BUILD_TYPE=Release",
            f"-DCMAKE_INSTALL_PREFIX={llvm_prefix}",
            f"-DLLVM_TARGETS_TO_BUILD={llvm_arch}",
            "-DLLVM_EXPERIMENTAL_TARGETS_TO_BUILD=M68k",
            "-DLLVM_ENABLE_PROJECTS=clang;lld",
            "-DLLVM_INSTALL_UTILS=ON", "-DLLVM_INCLUDE_TESTS=OFF",
            "-DLLVM_ENABLE_ASSERTIONS=OFF", "-DLLVM_ENABLE_ZSTD=OFF", *deployment,
        ])
        command = ["cmake", "--build", str(llvm_build), "--target", "install"]
        if args.jobs:
            command.extend(("--parallel", str(args.jobs)))
        run(command)
        run([str(llvm_config), "--targets-built"])
        return

    if not llvm_config.is_file():
        parser.error(f"LLVM build missing: {llvm_config}; run llvm component first")
    build_root.mkdir(parents=True, exist_ok=True)
    config = build_root / "rust-bootstrap.toml"
    config.write_text(
        (ROOT / "rust-bootstrap.toml").read_text()
        + f'\n[target.{host}]\nllvm-config = "{llvm_config.as_posix()}"\nllvm-has-rust-patches = true\n'
    )
    run([
        sys.executable, str(ROOT / "rust/x.py"), "--config", str(config),
        *([f"--jobs={args.jobs}"] if args.jobs else []),
        "build", "--stage", "1",
        "compiler/rustc", "library", "src/tools/cargo", "src/tools/rustdoc",
        # Editor support: the analyzer, and the server that expands procedural macros for it.
        "src/tools/rust-analyzer", "src/tools/rust-analyzer/crates/proc-macro-srv-cli",
    ], cwd=ROOT / "rust")
    stage1 = ROOT / "rust/build" / host / "stage1"
    if not (stage1 / "bin" / ("rustc.exe" if platform.system() == "Windows" else "rustc")).is_file():
        raise RuntimeError(f"stage-1 rustc missing: {stage1}")
    cargo_name = "cargo.exe" if platform.system() == "Windows" else "cargo"
    cargo = next((path for path in (
        ROOT / "rust/build" / host / "stage1-tools-bin" / cargo_name,
        ROOT / "rust/build" / host / "stage2-tools-bin" / cargo_name,
    ) if path.is_file()), None)
    if cargo is None:
        raise RuntimeError("forked Cargo build missing")
    analyzer = cargo.with_name(cargo_name.replace("cargo", "rust-analyzer"))
    if not analyzer.is_file():
        raise RuntimeError(f"rust-analyzer build missing: {analyzer}")
    rust_prefix = output_root / "rust"
    install_rust(stage1, [cargo, analyzer], ROOT / "rust/library", rust_prefix)
    print(f"Rust compiler: {rust_prefix}")


if __name__ == "__main__":
    main()
