#!/usr/bin/env python3
"""Checks what amiga-sys lets a program compile.

Each file in crates/amiga-sys/typecheck/src/bin starts with `//@ pass` or
`//@ fail: TEXT`. A pass case must type-check; a fail case must be rejected
with TEXT in the compiler's output. Then a program naming every raw vector
and link-library function is built, and the examples in the amiga-sys
documentation are compiled. Needs AMIGA_NDK.
"""
import os
import re
import subprocess
import sys
from pathlib import Path

toolchain = Path(__file__).resolve().parent.parent
project = toolchain / "crates/amiga-sys/typecheck"
rust = toolchain / "dist/aarch64-apple-darwin/rust/bin"
environment = dict(os.environ, RUSTC=str(rust / "rustc"))
environment.setdefault("CARGO_TARGET_DIR", str(project / "target"))
failures = 0
cases = sorted((project / "src/bin").glob("*.rs"))
for case in cases:
    header = case.read_text().splitlines()[0]
    if not header.startswith("//@ "):
        sys.exit(f"{case.name}: first line must be //@ pass or //@ fail: TEXT")
    expected = header[4:]
    result = subprocess.run([rust / "cargo", "check", "--quiet", "--bin", case.stem], cwd=project,
                            env=environment, capture_output=True, text=True)
    output = result.stdout + result.stderr
    if expected == "pass":
        problem = None if result.returncode == 0 else "does not compile"
    elif not expected.startswith("fail: "):
        sys.exit(f"{case.name}: unknown header {header!r}")
    elif result.returncode == 0:
        problem = "compiles"
    elif expected[6:] not in output:
        problem = f"rejected, but not with {expected[6:]!r}"
    else:
        problem = None
    if problem:
        failures += 1
        print(f"FAIL {case.stem}: {problem}")
        print("\n".join(line for line in output.splitlines() if line.startswith(("error", "warning: unused")))[:2000])
    else:
        print(f"ok   {case.stem}")
print(f"{len(cases) - failures} of {len(cases)} cases as expected")

llvm = toolchain / "dist/aarch64-apple-darwin/llvm/bin"
environment.update(RUSTDOC=str(rust / "rustdoc"), NOVUS_LLVM_BIN=str(llvm),
                   CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_LINKER=str(
                       toolchain / "amiga-link/target/aarch64-apple-darwin/release/amiga-link"))

# Type-checking does not allocate registers. Building a program that takes the
# address of every raw vector does, for each vector's inline assembly. It also
# names every link-library function (the extern blocks of alib, debug and
# ddebug), so each must link from what amiga-sys supplies.
generated = max(Path(environment["CARGO_TARGET_DIR"]).rglob("out/exec.rs"), key=lambda path: path.stat().st_mtime).parent
modules = [(module.stem, module.read_text()) for module in sorted(generated.glob("*.rs"))]
vectors = [f"amiga_sys::{stem}::{name}" for stem, text in modules for name in re.findall(r"^pub unsafe fn (\w+)\(", text, re.M)]
support = [f"amiga_sys::{stem}::{name}" for stem, text in modules
           for block in re.findall(r'^unsafe extern "C" \{\n(.*?)^\}', text, re.M | re.S)
           for name in re.findall(r"^    pub fn (\w+)\(", block, re.M)]
example = project / "examples/every_vector.rs"
example.parent.mkdir(exist_ok=True)
example.write_text("fn main() {\n" + "".join(f"    core::hint::black_box({vector} as usize);\n" for vector in vectors + support) + "}\n")
for profile in ([], ["--release"]):
    result = subprocess.run([rust / "cargo", "build", "--quiet", "--example", "every_vector", *profile], cwd=project,
                            env=environment, capture_output=True, text=True)
    name = "release" if profile else "debug"
    if result.returncode:
        failures += 1
        print(f"FAIL every vector builds ({name})")
        print("\n".join(line for line in result.stderr.splitlines() if line.startswith(("error", "   -->")))[:2000])
    else:
        print(f"ok   every vector builds ({name}): {len(vectors)} vectors, {len(support)} link-library functions")

# Every example in the amiga-sys documentation must compile for the target.
# All are marked `no_run`: running needs an Amiga, and `stdcheck --novus-check ndk` does it.
result = subprocess.run([rust / "cargo", "test", "--doc", "-p", "amiga-sys"], cwd=toolchain / "crates",
                        env=environment, capture_output=True, text=True)
summary = [line for line in result.stdout.splitlines() if line.startswith("test result")]
if result.returncode or not summary:
    failures += 1
    print("FAIL documentation examples")
    print((result.stdout + result.stderr)[-3000:])
else:
    print(f"ok   documentation examples: {summary[-1]}")
sys.exit(1 if failures else 0)
