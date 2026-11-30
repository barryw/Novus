import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


llvm_bin = Path(sys.argv[1])
root = Path(__file__).resolve().parents[1]
source = Path(__file__).parent
with tempfile.TemporaryDirectory() as directory:
    directory = Path(directory)
    c_obj = directory / "interop-c.o"
    asm_obj = directory / "interop-asm.o"
    elf = directory / "interop.elf"
    hunk = directory / "interop"
    subprocess.run([llvm_bin / "clang", "-target", "m68k-unknown-amigaos",
                    "-mcpu=68020", "-O2", "-ffreestanding", "-fno-builtin",
                    "-nostdlib", "-c", source / "clang-interop.c", "-o", c_obj], check=True)
    subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", "-mcpu=M68020",
                    "-filetype=obj", "-o", asm_obj, source / "clang-interop.s"], check=True)
    subprocess.run([llvm_bin / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                    "--gc-sections", "-T", root / "amiga-link/amiga.ld",
                    "-o", elf, asm_obj, c_obj], check=True)
    subprocess.run([llvm_bin / "llvm-amiga-hunk", elf, hunk], check=True)
    if "--vamos" in sys.argv[2:]:
        if not shutil.which("vamos"):
            raise RuntimeError("vamos is required for --vamos")
        subprocess.run(["vamos", "-C", "68020", "--vols-base-dir", directory / "vamos-vols", hunk], check=True)
    print(f"PASS 68020 C/assembly bidirectional calls ({hunk.stat().st_size} bytes)")
