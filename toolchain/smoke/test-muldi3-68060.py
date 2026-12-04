"""Check the 68060-safe 64-bit multiply helper against exact products."""

import random
import subprocess
import sys
import tempfile
from pathlib import Path


llvm_bin = Path(sys.argv[1])
root = Path(__file__).resolve().parents[1]
assembly = root / "rust/library/compiler-builtins/compiler-builtins/src/int/muldi3_68060.s"
edges = (0, 1, 2, 0xffff, 0x10000, 0xffffffff, 0x100000000,
         0x100000001, 0x7fffffffffffffff, 0x8000000000000000,
         0xffffffffffffffff, 0x123456789abcdef0)
rng = random.Random(0x68060)
pairs = [(a, b) for a in edges for b in edges]
pairs.extend((rng.getrandbits(64), rng.getrandbits(64)) for _ in range(256))

with tempfile.TemporaryDirectory() as temporary:
    directory = Path(temporary)
    source = directory / "vectors.c"
    lines = [
        "#include <stdint.h>",
        "extern uint64_t __muldi3(uint64_t, uint64_t);",
        "struct vector { uint32_t ah, al, bh, bl, eh, el; };",
        "static const struct vector vectors[] = {",
    ]
    for a, b in pairs:
        expected = a * b & 0xffffffffffffffff
        lines.append("  {0x%08x, 0x%08x, 0x%08x, 0x%08x, 0x%08x, 0x%08x}," %
                     (a >> 32, a & 0xffffffff, b >> 32, b & 0xffffffff,
                      expected >> 32, expected & 0xffffffff))
    lines += [
        "};",
        "int check_muldi3(void) {",
        "  for (unsigned i = 0; i < sizeof(vectors) / sizeof(vectors[0]); ++i) {",
        "    uint64_t a = ((uint64_t)vectors[i].ah << 32) | vectors[i].al;",
        "    uint64_t b = ((uint64_t)vectors[i].bh << 32) | vectors[i].bl;",
        "    uint64_t result = __muldi3(a, b);",
        "    if ((uint32_t)(result >> 32) != vectors[i].eh ||",
        "        (uint32_t)result != vectors[i].el) return i + 1;",
        "  }",
        "  return 0;",
        "}",
    ]
    source.write_text("\n".join(lines) + "\n")
    start = directory / "start.s"
    start.write_text('.section .text.start,"ax"\n.globl _start\n_start:\n'
                     '    jsr check_muldi3\n    rts\n')
    objects = [directory / name for name in ("start.o", "muldi3.o", "vectors.o")]
    subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", "-mcpu=M68060",
                    "-filetype=obj", "-o", objects[0], start], check=True)
    subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", "-mcpu=M68060",
                    "-filetype=obj", "-o", objects[1], assembly], check=True)
    subprocess.run([llvm_bin / "clang", "-target", "m68k-unknown-amigaos",
                    "-mcpu=68060", "-O2", "-ffreestanding", "-fno-builtin",
                    "-nostdlib", "-c", source, "-o", objects[2]], check=True)
    elf = directory / "vectors.elf"
    hunk = directory / "vectors"
    subprocess.run([llvm_bin / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                    "--gc-sections", "-T", root / "amiga-link/amiga.ld",
                    "-o", elf, *objects], check=True)
    subprocess.run([llvm_bin / "llvm-amiga-hunk", elf, hunk], check=True)
    if "--vamos" in sys.argv[2:]:
        # 68040 executes this 68060-safe instruction subset; FS-UAE checks true 68060.
        subprocess.run(["vamos", "-C", "68040", "--vols-base-dir",
                        directory / "volumes", hunk], check=True)
    print(f"PASS 68060 __muldi3 ({len(pairs)} exact products, {hunk.stat().st_size} bytes)")
