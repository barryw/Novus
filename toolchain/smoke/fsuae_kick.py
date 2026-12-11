"""Shared by the FS-UAE harnesses: assembles standalone 68k programs, and starts
hostdir-kick on a boot drive.

FS-UAE can leave a packet to a host-directory drive unanswered until another one
completes (OS_DEFECTS.md, "In the emulator"); hostdir-kick sends DH0: one a second,
so no test waits on a lost reply. NOVUS_NO_KICK=1 leaves it out. For shell harnesses,
`python3 fsuae_kick.py DRIVE` does the same and prints the Startup-Sequence line.
"""

import os
import platform
import subprocess
import sys
from pathlib import Path
from runpy import run_path

ROOT = Path(__file__).resolve().parents[1]


def llvm_bin() -> Path:
    host, _ = run_path(str(ROOT / "build-toolchain.py"))["host_spec"](platform.system(), platform.machine())
    return ROOT / "dist" / host / "llvm/bin"


def assemble(source: Path, hunk: Path, llvm: Path | None = None) -> None:
    """Assembles a standalone 68k program into the Amiga Hunk file `hunk`; its object
    and ELF files go beside it."""
    llvm = llvm or llvm_bin()
    obj, elf = hunk.with_suffix(".o"), hunk.with_suffix(".elf")
    subprocess.run([llvm / "llvm-mc", "-triple=m68k", "-mcpu=M68020",
                    "-filetype=obj", "-o", obj, source], check=True)
    subprocess.run([llvm / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                    "--gc-sections", "-T", ROOT / "amiga-link/amiga.ld",
                    "-o", elf, obj], check=True)
    subprocess.run([llvm / "llvm-amiga-hunk", elf, hunk], check=True)


def kick(drive: Path, llvm: Path | None = None) -> str:
    """Puts hostdir-kick in the root of `drive` and returns the Startup-Sequence line
    that starts it, to go first; "" with NOVUS_NO_KICK=1."""
    if os.environ.get("NOVUS_NO_KICK") == "1":
        return ""
    hunk = drive.parent / "hostdir-kick"
    assemble(Path(__file__).with_name("hostdir-kick.s"), hunk, llvm)
    (drive / "hostdir-kick").write_bytes(hunk.read_bytes())
    return "Run >NIL: hostdir-kick\n"


if __name__ == "__main__":
    print(kick(Path(sys.argv[1]).resolve()), end="")
