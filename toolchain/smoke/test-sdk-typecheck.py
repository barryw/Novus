#!/usr/bin/env python3
"""Checks what the SDK's macros and safe types let a program compile.

Every directory under crates/amiga/typecheck is a Cargo project of cases,
one area each (its own dependencies and features). Each file in its src/bin
starts with `//@ pass` or `//@ fail: TEXT`. A pass case must type-check for
the Amiga; a fail case must be rejected with TEXT in the compiler's output.
Name one area to check only that: test-sdk-typecheck.py readargs. Needs
AMIGA_NDK.
"""
import os
import re
import subprocess
import sys
from pathlib import Path

toolchain = Path(__file__).resolve().parent.parent
rust = toolchain / "dist/aarch64-apple-darwin/rust/bin"
areas = sorted(path.parent for path in (toolchain / "crates/amiga/typecheck").glob("*/Cargo.toml"))
if len(sys.argv) > 1:
    areas = [area for area in areas if area.name in sys.argv[1:]]
    if not areas:
        sys.exit(f"no case area named {sys.argv[1:]}")
total = failures = 0
for area in areas:
    environment = dict(os.environ, RUSTC=str(rust / "rustc"))
    environment.setdefault("CARGO_TARGET_DIR", str(area / "target"))
    for case in sorted((area / "src/bin").glob("*.rs")):
        total += 1
        header = case.read_text().splitlines()[0]
        if not header.startswith("//@ "):
            sys.exit(f"{area.name}/{case.name}: first line must be //@ pass or //@ fail: TEXT")
        expected = header[4:]
        result = subprocess.run([rust / "cargo", "check", "--quiet", "--bin", case.stem], cwd=area,
                                env=environment, capture_output=True, text=True)
        output = result.stdout + result.stderr
        if expected == "pass":
            problem = None if result.returncode == 0 else "does not compile"
        elif not expected.startswith("fail: "):
            sys.exit(f"{area.name}/{case.name}: unknown header {header!r}")
        elif result.returncode == 0:
            problem = "compiles"
        elif expected[6:] not in output:
            problem = f"rejected, but not with {expected[6:]!r}"
        else:
            problem = None
        if problem:
            failures += 1
            print(f"FAIL {area.name}/{case.stem}: {problem}")
            print("\n".join(line for line in output.splitlines() if line.startswith(("error", "warning: unused")))[:2000])
        else:
            print(f"ok   {area.name}/{case.stem}")
print(f"{total - failures} of {total} cases as expected")

# An owner made from a handle borrows it, and the handle's drop releases what
# was made from it and is still listed. A struct with a lifetime and no Drop
# impl does not keep its borrow until it is dropped (the compiler ignores
# references and PhantomData in drop glue), so `drop(handle)` would compile
# while the owner lives and its state would be released twice. Every struct
# with a lifetime that holds a Tracked state needs a Drop impl in its file.
def closing(text, start):
    depth = 0
    for index in range(start, len(text)):
        depth += {"{": 1, "(": 1, "}": -1, ")": -1}.get(text[index], 0)
        if depth == 0:
            return index
    return len(text)

unheld = []
for crate in ("amiga-sys", "amiga-core", "amiga"):
    for source in sorted((toolchain / "crates" / crate / "src").rglob("*.rs")):
        text = source.read_text()
        for match in re.finditer(r"\bstruct (\w+)<\s*'\w+[^{(;]*([{(])", text):
            body = text[match.start(2):closing(text, match.start(2)) + 1]
            if "Tracked" in body and not re.search(rf"\bimpl\b[^{{;]*\bDrop for {match.group(1)}\b", text):
                unheld.append(f"{source.relative_to(toolchain)}:{text.count(chr(10), 0, match.start()) + 1}: {match.group(1)}")
if unheld:
    failures += 1
    print(f"FAIL owners keep their borrow until dropped: {len(unheld)} without a Drop impl")
    print("\n".join(unheld))
else:
    print("ok   owners keep their borrow until dropped")
sys.exit(1 if failures else 0)
