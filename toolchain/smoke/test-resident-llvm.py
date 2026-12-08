import os
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path
from runpy import run_path


root = Path(__file__).resolve().parents[1]
build = run_path(str(root / "build-resident-llvm.py"))["build"]
llvm = run_path(str(root / "build-resident-llvm.py"))["LLVM"]
if not os.environ.get("AMIGA_NDK"):
    raise RuntimeError("set AMIGA_NDK before resident smoke")

with tempfile.TemporaryDirectory() as directory:
    directory = Path(directory)
    volume = directory / "volume"
    volume.mkdir()
    for kind, package in (("library", "library-stub"),
                          ("library", "library-macro-smoke"),
                          ("library", "library-opener-smoke"),
                          ("device", "device-stub"),
                          ("device", "device-macro-smoke"),
                          ("device", "device-async-smoke"),
                          ("boopsi", "boopsi-stub"),
                          ("boopsi", "class-macro-smoke"),
                          ("datatype", "datatype-stub"),
                          ("datatype", "qoi"),
                          ("rom", "rom-stub")):
        artifact = build(kind, package)
        data = artifact.read_bytes()
        assert struct.unpack_from(">I", data)[0] == 0x3F3
        assert b"\x4a\xfc" in data
        shutil.copy2(artifact, volume / artifact.name)
        print(f"PASS LLVM {package} Hunk ({len(data)} bytes)")
        assert b"NOVUS_LIBRARY_" not in data and b"NOVUS_DEVICE_" not in data, "manifest left in the Hunk"
        if kind == "library":
            stem = artifact.stem
            developer = artifact.parent / f"{package}-dev"
            for relative in (f"FD/{stem}_lib.fd", f"SFD/{stem}_lib.sfd", f"Include_H/clib/{stem}_protos.h",
                             f"Include_H/proto/{stem}.h", f"Include_H/inline/{stem}.h",
                             f"Include_H/inline/{stem}_protos.h", f"{stem}.lvo"):
                assert (developer / relative).is_file(), f"missing {developer / relative}"
            print(f"PASS LLVM {package} interface files in {developer.name}")
        if kind == "datatype":
            descriptor = artifact.with_suffix(".dtyp").read_bytes()
            assert descriptor.startswith(b"FORM") and b"DTYP" in descriptor
            print(f"PASS LLVM {package} DTYP descriptor ({len(descriptor)} bytes)")

    for client in ("resident-library-client", "resident-mathutils-client"):
        source = Path(__file__).with_name(f"{client}.s")
        object_file = directory / f"{client}.o"
        elf = directory / f"{client}.elf"
        hunk = directory / client
        subprocess.run([llvm / "llvm-mc", "-triple=m68k", "-mcpu=M68020",
                        "-filetype=obj", "-o", object_file, source], check=True)
        subprocess.run([llvm / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                        "--gc-sections", "-T", root / "amiga-link/amiga.ld",
                        "-o", elf, object_file], check=True)
        subprocess.run([llvm / "llvm-amiga-hunk", elf, hunk], check=True)
        if "--vamos" in sys.argv[1:]:
            subprocess.run(["vamos", "-C", "68020", "--vols-base-dir", directory / "vamos-vols",
                            "-V", f"tmp:{volume}", hunk], check=True)
            print(f"PASS {client} OpenLibrary, vector calls, CloseLibrary in vamos")
