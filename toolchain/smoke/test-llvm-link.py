import struct
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


llvm_bin = Path(sys.argv[1])
root = Path(__file__).resolve().parents[1]
source = Path(__file__).with_name("llvm-mc.s")
with tempfile.TemporaryDirectory() as directory:
    directory = Path(directory)
    obj = directory / "smoke.o"
    elf = directory / "smoke.elf"
    hunk = directory / "smoke.hunk"
    subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", "-mcpu=M68020",
                    "-filetype=obj", "-o", obj, source], check=True)
    subprocess.run([llvm_bin / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                    "--gc-sections", "-T", root / "amiga-link/amiga.ld",
                    "-o", elf, obj], check=True)
    subprocess.run([llvm_bin / "llvm-amiga-hunk", elf, hunk], check=True)
    data = hunk.read_bytes()
    assert len(data) % 4 == 0
    words = struct.unpack(f">{len(data) // 4}I", data)
    assert words[:5] == (0x3F3, 0, 1, 0, 0)
    assert words[5] == words[7] and words[6] == 0x3E9
    image = data[32:32 + words[7] * 4]
    tail = words[8 + words[7]:]
    assert tail[:3] == (0x3EC, 1, 0)
    assert tail[-2:] == (0, 0x3F2)
    relocation_offset = tail[3]
    pointer = struct.unpack_from(">I", image, relocation_offset)[0]
    assert image[pointer:pointer + 4] == bytes.fromhex("12345678")
    print(f"PASS LLVM M68k ELF to Amiga Hunk ({len(data)} bytes)")

    bss_obj = directory / "bss.o"
    bss_elf = directory / "bss.elf"
    bss_hunk = directory / "bss.hunk"
    subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", "-mcpu=M68020",
                    "-filetype=obj", "-o", bss_obj, source.with_name("llvm-bss.s")], check=True)
    subprocess.run([llvm_bin / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                    "--gc-sections", "-T", root / "amiga-link/amiga.ld",
                    "-o", bss_elf, bss_obj], check=True)
    subprocess.run([llvm_bin / "llvm-amiga-hunk", bss_elf, bss_hunk], check=True)
    bss_data = bss_hunk.read_bytes()
    bss_words = struct.unpack(f">{len(bss_data) // 4}I", bss_data)
    assert bss_words[:9] == (0x3F3, 0, 2, 0, 1, 3, 1024, 0x3E9, 3)
    assert bss_words[12:] == (0x3EC, 1, 1, 2, 0, 0x3F2, 0x3EB, 1024, 0x3F2)
    assert struct.unpack_from(">I", bss_data, 36 + 2)[0] == 0
    assert len(bss_data) < 128
    if "--vamos" in sys.argv[2:]:
        if not shutil.which("vamos"):
            raise RuntimeError("vamos is required for --vamos")
        subprocess.run(["vamos", "-C", "68020", "--vols-base-dir", directory / "vamos-vols", bss_hunk], check=True)
    print(f"PASS 68020 BSS Hunk ({len(bss_data)} bytes; 4096 zeroed bytes at load)")

    pc_obj = directory / "pcrel.o"
    pc_elf = directory / "pcrel.elf"
    pc_hunk = directory / "pcrel.hunk"
    subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", "-mcpu=M68020",
                    "-filetype=obj", "-o", pc_obj, source.with_name("llvm-bss-pcrel.s")], check=True)
    subprocess.run([llvm_bin / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                    "--gc-sections", "-T", root / "amiga-link/amiga.ld",
                    "-o", pc_elf, pc_obj], check=True)
    subprocess.run([llvm_bin / "llvm-amiga-hunk", pc_elf, pc_hunk], check=True)
    pc_data = pc_hunk.read_bytes()
    assert struct.unpack_from(">5I", pc_data) == (0x3F3, 0, 1, 0, 0)
    assert len(pc_data) > 4096  # PC-relative BSS reference needs one contiguous hunk
    if "--vamos" in sys.argv[2:]:
        subprocess.run(["vamos", "-C", "68020", "--vols-base-dir", directory / "vamos-vols", pc_hunk], check=True)
    print("PASS 68020 PC-relative BSS reference")

    header_obj = directory / "segment-header.o"
    header_elf = directory / "segment-header.elf"
    header_hunk = directory / "segment-header.hunk"
    subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", "-mcpu=M68020",
                    "-filetype=obj", "-o", header_obj,
                    source.with_name("llvm-segment-header.s")], check=True)
    subprocess.run([llvm_bin / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                    "--gc-sections", "-T", root / "amiga-link/amiga.ld",
                    "-o", header_elf, header_obj], check=True)
    subprocess.run([llvm_bin / "llvm-amiga-hunk", header_elf, header_hunk], check=True)
    header_data = header_hunk.read_bytes()
    header_words = struct.unpack(f">{len(header_data) // 4}I", header_data)
    assert header_words[:8] == (0x3F3, 0, 1, 0, 0, 2, 0x3E9, 2)
    assert header_words[9:14] == (0xFFFFFFFC, 0x3EC, 1, 0, 4)
    print("PASS segment header relocation before _start")

    aligned_obj = directory / "overalign.o"
    aligned_elf = directory / "overalign.elf"
    aligned_hunk = directory / "overalign.hunk"
    subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", "-mcpu=M68020",
                    "-filetype=obj", "-o", aligned_obj,
                    source.with_name("llvm-overalign.s")], check=True)
    subprocess.run([llvm_bin / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                    "--gc-sections", "-T", root / "amiga-link/amiga.ld",
                    "-o", aligned_elf, aligned_obj], check=True)
    subprocess.run([llvm_bin / "llvm-amiga-hunk", aligned_elf, aligned_hunk], check=True)
    aligned_data = aligned_hunk.read_bytes()
    aligned_words = struct.unpack(f">{len(aligned_data) // 4}I", aligned_data)
    assert aligned_words[:5] == (0x3F3, 0, 1, 0, 0)
    aligned_image = aligned_data[32:32 + aligned_words[7] * 4]
    alignment, copy_size, table_offset, count = struct.unpack_from(">4I", aligned_image, 0x44)
    assert alignment == 64 and copy_size == table_offset == 0x60 and count == 2
    assert struct.unpack_from(">2I", aligned_image, table_offset) == (2, 8)
    print("PASS over-aligned image relocation metadata")

    large_obj = directory / "large-reloc.o"
    large_elf = directory / "large-reloc.elf"
    large_hunk = directory / "large-reloc.hunk"
    subprocess.run([llvm_bin / "llvm-mc", "-triple=m68k", "-mcpu=M68020",
                    "-filetype=obj", "-o", large_obj,
                    source.with_name("llvm-large-reloc.s")], check=True)
    subprocess.run([llvm_bin / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                    "--gc-sections", "-T", root / "amiga-link/amiga.ld",
                    "-o", large_elf, large_obj], check=True)
    subprocess.run([llvm_bin / "llvm-amiga-hunk", large_elf, large_hunk], check=True)
    large_data = large_hunk.read_bytes()
    large_words = struct.unpack(f">{len(large_data) // 4}I", large_data)
    position = 8 + large_words[7]
    assert large_words[position] == 0x3EC
    position += 1
    groups = []
    while large_words[position]:
        count, target = large_words[position:position + 2]
        assert target == 0
        groups.append(count)
        position += count + 2
    assert sum(groups) == 65536 and len(groups) > 1
    assert max(groups) <= 0x7fff
    print(f"PASS large Hunk relocation table ({len(groups)} groups)")
