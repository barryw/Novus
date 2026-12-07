#!/usr/bin/env python3
"""Checks what amiga-sys lets a program compile.

Each file in crates/amiga-sys/typecheck/src/bin starts with `//@ pass` or
`//@ fail: TEXT`. A pass case must type-check; a fail case must be rejected
with TEXT in the compiler's output. Needs AMIGA_NDK.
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
sys.exit(1 if failures else 0)
