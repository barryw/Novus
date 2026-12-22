#!/usr/bin/env python3
"""Build the relocatable handler startup support for Amiga GCC clients."""
import argparse
import os
import shutil
from pathlib import Path
from runpy import run_path
import subprocess
from tempfile import TemporaryDirectory


def build(output: Path):
    header = output.with_suffix(".h")
    if header == output:
        raise ValueError("Use distinct object and header filenames")
    root = Path(__file__).resolve().parent
    sdk = run_path(str(root / "build-executable-llvm.py"))
    rust, llvm, crates = (sdk[name] for name in ("RUST", "LLVM", "CRATES"))
    env = os.environ.copy()
    target = Path(env.get("CARGO_TARGET_DIR", crates / "target")).resolve()
    env.update(RUSTC=str(rust / "rustc"), CARGO_TARGET_DIR=str(target))
    # Imported 68000 handlers call this object before their packet loop.
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join([
        "-C", "target-cpu=M68000", "-C", "relocation-model=static", "-C", "panic=abort",
    ])
    library = rust.parent / "lib/rustlib/src/rust/library"
    sdk["verify_packaged_source"](root / "rust/library", library)
    sdk["fingerprint_rustflags"](env, library, (rust / "rustc", llvm / "ld.lld"))
    triple = "m68020-unknown-amigaos"
    subprocess.run([rust / "cargo", "rustc", "--locked", "--manifest-path", crates / "Cargo.toml",
                    "-p", "amiga-core", "--lib", "--features", "runtime", "--crate-type", "staticlib",
                    "--target", triple, "--release", "-Zbuild-std=core,alloc,compiler_builtins"],
                   cwd=root, env=env, check=True)
    with TemporaryDirectory() as temporary:
        work = Path(temporary)
        subprocess.run([llvm / "llvm-mc", "-triple=m68k", "-mcpu=M68000", "-filetype=obj",
                        root / "amiga-link/src/alib-llvm.s", "-o", work / "alib.o"], check=True)
        script = work / "handler.ld"
        script.write_text("SECTIONS { .text : { *(.text .text.*) *(.rodata .rodata.*) } "
                          "/DISCARD/ : { *(.llvmbc .llvmcmd .comment) } }\n")
        entry = "novus_handler_take_image"
        obj = work / "handler.o"
        subprocess.run([llvm / "ld.lld", "-r", "-S", "--gc-sections", "-u", entry, "-T", script,
                        "-o", obj, target / triple / "release/libamiga_core.a", work / "alib.o"], check=True)
        undefined = subprocess.check_output([llvm / "llvm-nm", "-u", obj], text=True)
        if undefined:
            raise ValueError("Handler support needs unavailable runtime symbols: " + undefined)
        subprocess.run([llvm / "llvm-objcopy", "--redefine-sym", f"{entry}=_{entry}", obj, output],
                       check=True)
        shutil.copyfile(crates / "amiga-core/include/novus/handler.h", header)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="ELF relocatable object for the Amiga GCC build")
    build(parser.parse_args().output.resolve())
