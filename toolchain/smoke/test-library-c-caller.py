"""Build library-opener-smoke and a clang C client of its generated headers.

usage: test-library-c-caller.py OUTPUT_DIR

Writes OUTPUT_DIR/Libs/library-opener-smoke.library and OUTPUT_DIR/libcaller,
ready to copy onto an Amiga volume; run libcaller there. Needs AMIGA_NDK.
"""

import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from runpy import run_path


root = Path(__file__).resolve().parents[1]
builder = run_path(str(root / "build-resident-llvm.py"))
llvm = builder["LLVM"]
ndk = os.environ.get("AMIGA_NDK")
if not ndk or len(sys.argv) != 2:
    raise SystemExit(__doc__)
output = Path(sys.argv[1])
library = builder["build"]("library", "library-opener-smoke")
headers = library.parent / "library-opener-smoke-dev/Include_H"
(output / "Libs").mkdir(parents=True, exist_ok=True)
shutil.copy2(library, output / "Libs" / library.name)
with tempfile.TemporaryDirectory() as directory:
    directory = Path(directory)
    c_obj = directory / "libcaller.o"
    elf = directory / "libcaller.elf"
    subprocess.run([llvm / "clang", "-target", "m68k-unknown-amigaos", "-mcpu=68020", "-O2",
                    "-ffreestanding", "-fno-builtin", "-nostdlib", "-Wall", "-Werror",
                    "-I", headers, "-I", Path(ndk) / "Include_H",
                    "-c", Path(__file__).with_name("library-c-caller.c"), "-o", c_obj], check=True)
    subprocess.run([llvm / "ld.lld", "-m", "m68kelf", "--emit-relocs", "--gc-sections",
                    "-T", root / "amiga-link/amiga.ld", "-o", elf, c_obj], check=True)
    subprocess.run([llvm / "llvm-amiga-hunk", elf, output / "libcaller"], check=True)
print(f"PASS built {output / 'libcaller'} and {output / 'Libs' / library.name}")
