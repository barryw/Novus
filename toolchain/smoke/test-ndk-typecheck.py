#!/usr/bin/env python3
"""Checks what amiga-sys lets a program compile.

Each file in crates/amiga-sys/typecheck/src/bin starts with `//@ pass` or
`//@ fail: TEXT`. A pass case must type-check; a fail case must be rejected
with TEXT in the compiler's output. Then the examples in the amiga-sys
documentation are compiled. Needs AMIGA_NDK.
"""
import os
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

# Every example in the amiga-sys documentation must compile for the target.
# All are marked `no_run`: running needs an Amiga, and `stdcheck --novus-check ndk` does it.
llvm = toolchain / "dist/aarch64-apple-darwin/llvm/bin"
environment.update(RUSTDOC=str(rust / "rustdoc"), NOVUS_LLVM_BIN=str(llvm),
                   CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_LINKER=str(
                       toolchain / "amiga-link/target/aarch64-apple-darwin/release/amiga-link"))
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
