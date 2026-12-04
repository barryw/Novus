import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path


llvm_bin = Path(sys.argv[1])
root = Path(__file__).resolve().parents[1]
source = Path(__file__).parent
cpus = ("68020", "68030", "68040", "68060", "68080")

with tempfile.TemporaryDirectory() as directory:
    directory = Path(directory)
    for cpu in cpus:
        macros = subprocess.run(
            [llvm_bin / "clang", "-target", "m68k-unknown-amigaos",
             f"-mcpu={cpu}", "-dM", "-E", source / "cpu-profile.c"],
            check=True, capture_output=True, text=True,
        ).stdout
        assert f"#define __mc{cpu}__ 1" in macros
        assert "__HAVE_68881__" not in macros
        assert "__GCC_HAVE_SYNC_COMPARE_AND_SWAP_4" not in macros

        assembly = directory / f"cpu{cpu}.s"
        subprocess.run(
            [llvm_bin / "clang", "-target", "m68k-unknown-amigaos",
             f"-mcpu={cpu}", "-O2", "-S", source / "cpu-profile.c", "-o", assembly],
            check=True,
        )
        assert "__adddf3" in assembly.read_text()  # default soft float
        wide = assembly.read_text().split("wide_product:", 1)[1].split(".Lfunc_end", 1)[0]
        if cpu == "68060":
            assert "__muldi3" in wide and not any(
                ":" in line and "mul" in line for line in wide.splitlines()
            ), wide
        else:
            assert "mulu.l" in wide and "__muldi3" not in wide, wide
        swap = assembly.read_text().split("byte_swap:", 1)[1].split(".Lfunc_end", 1)[0]
        assert swap.count("ror.w\t#8") == 2 and swap.count("swap\t") == 1, swap
        rotate = assembly.read_text().split("rotate_halves:", 1)[1].split(".Lfunc_end", 1)[0]
        assert rotate.count("swap\t") == 1 and "rol.l" not in rotate, rotate
        rotate_right = assembly.read_text().split("rotate_right_halves:", 1)[1].split(".Lfunc_end", 1)[0]
        assert rotate_right.count("swap\t") == 1 and "ror.l" not in rotate_right, rotate_right

        hard_float = subprocess.run(
            [llvm_bin / "clang", "-target", "m68k-unknown-amigaos",
             f"-mcpu={cpu}", "-mhard-float", "-S", source / "cpu-profile.c",
             "-o", directory / f"cpu{cpu}-hard.s"],
            capture_output=True, text=True,
        )
        assert hard_float.returncode != 0 and "unsupported option" in hard_float.stderr

        c_obj = directory / f"cpu{cpu}-c.o"
        asm_obj = directory / f"cpu{cpu}-asm.o"
        elf = directory / f"cpu{cpu}.elf"
        hunk = directory / f"cpu{cpu}"
        subprocess.run(
            [llvm_bin / "clang", "-target", "m68k-unknown-amigaos",
             f"-mcpu={cpu}", "-O2", "-ffreestanding", "-fno-builtin",
             "-nostdlib", "-c", source / "clang-interop.c", "-o", c_obj],
            check=True,
        )
        mc = subprocess.run(
            [llvm_bin / "llvm-mc", "-triple=m68k", f"-mcpu=M{cpu}",
             "-filetype=obj", "-o", asm_obj, source / "clang-interop.s"],
            capture_output=True, text=True,
        )
        assert mc.returncode == 0 and not mc.stderr, mc.stderr
        subprocess.run(
            [llvm_bin / "ld.lld", "-m", "m68kelf", "--emit-relocs",
             "--gc-sections", "-T", root / "amiga-link/amiga.ld",
             "-o", elf, asm_obj, c_obj],
            check=True,
        )
        subprocess.run([llvm_bin / "llvm-amiga-hunk", elf, hunk], check=True)
        assert struct.unpack_from(">I", hunk.read_bytes())[0] == 0x3F3

        if "--vamos" in sys.argv[2:] and cpu in ("68020", "68040"):
            if not shutil.which("vamos"):
                raise RuntimeError("vamos is required for --vamos")
            subprocess.run(
                ["vamos", "-C", cpu, "--vols-base-dir", directory / "vamos-vols", hunk],
                check=True,
            )
        print(f"PASS {cpu} C/assembly link ({hunk.stat().st_size} bytes)")
