#!/usr/bin/env python3
"""Build an Exec resident module with the Novus Rust and LLVM host tools."""

import argparse
import os
import platform
import re
import shutil
import struct
import subprocess
import tempfile
import tomllib
from pathlib import Path
from runpy import run_path


ROOT = Path(__file__).resolve().parent
HOST, _ = run_path(str(ROOT / "build-toolchain.py"))["host_spec"](
    platform.system(), platform.machine()
)
LLVM = ROOT / "dist" / HOST / "llvm/bin"
RUST = ROOT / "dist" / HOST / "rust/bin"
CRATES = ROOT / "crates"
EXPORT_REGISTERS = {f"d{n}" for n in range(8)} | {f"a{n}" for n in range(6)}
fingerprint_rustflags = run_path(str(ROOT / "stdlib_cache.py"))["fingerprint_rustflags"]
verify_packaged_source = run_path(str(ROOT / "stdlib_cache.py"))["verify_packaged_source"]


def build(kind: str, package: str, project_dir: Path | None = None) -> Path:
    formats = {"library": ("library", "library"),
               "device": ("device", "device"),
               "boopsi": ("class", "class"),
               "datatype": ("class", "datatype"),
               "rom": ("rom", "rommod")}
    if kind not in formats:
        raise ValueError(f"unsupported LLVM resident type: {kind}")
    resident_kind, extension = formats[kind]
    if not re.fullmatch(r"[a-z][a-z0-9-]*", package):
        raise ValueError(f"invalid package name: {package}")
    project = Path(project_dir).resolve() if project_dir is not None else CRATES / "projects" / package
    if not (project / "Cargo.toml").is_file():
        raise FileNotFoundError(f"project not found: {project}")
    source = project / "resident-llvm.s"
    if not source.exists():
        if (project / "resident.s").exists():
            raise ValueError(f"{project / 'resident.s'} uses legacy assembly; port it to resident-llvm.s")
        source = CRATES / "resident" / f"{resident_kind}-llvm.s"
    ndk = os.environ.get("AMIGA_NDK")
    if not ndk or not Path(ndk).is_dir():
        raise ValueError("AMIGA_NDK must point to installed Amiga NDK")
    for tool in (LLVM / "llvm-mc", LLVM / "ld.lld", LLVM / "llvm-amiga-hunk",
                 LLVM / "llvm-nm", LLVM / "llvm-ar", LLVM / "llvm-objcopy",
                 RUST / "cargo", RUST / "rustc"):
        if not tool.is_file():
            raise FileNotFoundError(f"tool missing: {tool}")

    environment = os.environ.copy()
    environment["RUSTC"] = str(RUST / "rustc")
    if project_dir is not None:
        environment.setdefault("CARGO_TARGET_DIR", str(CRATES / "target"))
        environment.setdefault("CARGO_PROFILE_RELEASE_PANIC", "abort")
        environment.setdefault("CARGO_PROFILE_RELEASE_OPT_LEVEL", "s")
        environment.setdefault("CARGO_PROFILE_RELEASE_LTO", "true")
        environment.setdefault("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1")
    packaged_library = RUST.parent / "lib/rustlib/src/rust/library"
    verify_packaged_source(ROOT / "rust/library", packaged_library)
    fingerprint_rustflags(environment, packaged_library,
                          (RUST / "rustc", LLVM / "llvm-mc", LLVM / "ld.lld",
                           LLVM / "llvm-amiga-hunk"))
    cargo = [RUST / "cargo", "build", "--release", "--lib"]
    cargo += (["--manifest-path", str(project / "Cargo.toml")]
              if project_dir is not None else ["-p", package])
    subprocess.run(cargo, cwd=CRATES, env=environment, check=True)
    output_dir = CRATES / environment.get("CARGO_TARGET_DIR", "target") / "m68020-unknown-amigaos/release"
    archive = output_dir / f"lib{package.replace('-', '_')}.a"
    if not archive.is_file():
        raise FileNotFoundError(f"Rust archive missing: {archive}")
    output = output_dir / f"{package}.{extension}"
    resident_name = f"{package}.resource" if kind == "rom" else output.name
    with tempfile.TemporaryDirectory(dir=output_dir) as directory:
        temporary = Path(directory)
        assembly = temporary / "resident.s"
        object_file = temporary / "resident.o"
        alib_object = temporary / "alib.o"
        elf = temporary / "resident.elf"
        hunk = temporary / "resident.hunk"
        version, revision = 1, 0
        descriptor_config = None
        extra_objects = []
        glue = ""
        symbols = subprocess.run([LLVM / "llvm-nm", "-A", "--defined-only", archive],
                                 capture_output=True, text=True, check=True).stdout
        listed = []
        for line in symbols.splitlines():
            parts = line.rsplit(":", 2)
            if len(parts) == 3:
                fields = parts[2].split()
                if len(fields) == 3:
                    listed.append((parts[1], fields[2]))
        suffix = {"device": "__NOVUS_DEVICE_BEGIN_IO",
                  "library": "__NOVUS_LIBRARY_MANIFEST",
                  "boopsi": "__NOVUS_CLASS_ENTRY",
                  "datatype": "__NOVUS_CLASS_ENTRY"}.get(kind)
        markers = ([(member, symbol) for member, symbol in listed if symbol.endswith(suffix)]
                   if suffix else [])
        if len(markers) > 1:
            raise ValueError(f"multiple declarative {kind} definitions in one archive")
        vector_table = "    .long module_value,-1\n"
        vector_bodies = "module_value:\n    move.l %a6,-(%sp)\n    jsr rust_library_value\n    adda.l #4,%sp\n    rts\n"
        if markers:
            member, symbol = markers[0]
            member_data = subprocess.run([LLVM / "llvm-ar", "p", archive, member],
                                         capture_output=True, check=True).stdout
            marker = {"device": b"NOVUS_DEVICE_V2\0", "library": b"NOVUS_LIBRARY_V2\0",
                      "boopsi": b"NOVUS_CLASS_V1\0", "datatype": b"NOVUS_DATATYPE_V1\0"}[kind]
            offset = member_data.find(marker)
            if offset < 0:
                raise ValueError(f"{kind} lacks a current manifest; rebuild with this toolchain's amiga-macros")
            fields = member_data[offset + len(marker):].split(b"\0")
            if kind == "boopsi" and fields:
                # The class names its file: NAME.class, NAME.image, or NAME.gadget.
                stem, _, extension = fields[0].decode().rpartition(".")
                if stem != package or extension not in ("class", "image", "gadget"):
                    raise ValueError(f"class name {fields[0].decode()} must be {package}.class, .image, or .gadget")
                output = output.with_name(fields[0].decode())
                resident_name = output.name
            if len(fields) < 4 or fields[0] != output.name.encode():
                raise ValueError(f"{kind} manifest name differs from artifact name")
            version, revision = int(fields[1]), int(fields[2])

            def member_symbol(name_suffix: str) -> str:
                found = [name for part, name in listed if part == member and name.endswith(name_suffix)]
                if len(found) != 1:
                    raise ValueError(f"{kind} symbol missing: {name_suffix}")
                return found[0]

            if kind in ("boopsi", "datatype"):
                promoted_symbols = [symbol]
                glue = (CRATES / "resident/class-macro-glue.s").read_text()
                glue = glue.replace("@ENTRY_SYMBOL@", symbol)
                if kind == "datatype":
                    if len(fields) < 6:
                        raise ValueError("datatype manifest truncated")
                    descriptor_config = {"name": package, "magic": bytes.fromhex(fields[3].decode()),
                                         "pattern": fields[4].decode(), "group": "pict",
                                         "kind": "binary", "id": package[:4]}
            elif kind == "device":
                entries = {key: member_symbol(f"__NOVUS_DEVICE_{key}")
                           for key in ("OPEN", "CLOSE", "BEGIN_IO", "ABORT_IO")}
                promoted_symbols = list(entries.values())
                glue = (CRATES / "resident/device-command-glue.s").read_text()
                for key, name in entries.items():
                    glue = glue.replace(f"@{key}_SYMBOL@", name)
            else:
                module, opener, count = fields[3].decode(), fields[4] == b"1", int(fields[5])
                if count < 1 or len(fields) < 7 + count * 2:
                    raise ValueError("library export manifest truncated")
                promoted_symbols = []
                bodies = []
                for index in range(count):
                    function = fields[6 + index * 2].decode()
                    registers = [name for name in fields[7 + index * 2].decode().split(",") if name]
                    if any(name not in EXPORT_REGISTERS for name in registers) or len(set(registers)) != len(registers):
                        raise ValueError(f"library export {function} has bad registers: {registers}")
                    found = member_symbol(f"__NOVUS_EXPORT_{module}_{function}")
                    promoted_symbols.append(found)
                    # C call: base first, then each register as 32 bits; D0 returns.
                    lines = ["    move.l %a6,-(%sp)",
                             *(f"    move.l %{name},-(%sp)" for name in reversed(registers)),
                             "    move.l %a6,-(%sp)",
                             f"    move.l {found},%a0",
                             "    jsr (%a0)",
                             f"    lea ({4 * (len(registers) + 1)},%sp),%sp",
                             "    move.l (%sp)+,%a6",
                             "    rts"]
                    bodies.append(f"module_export_{index}:\n" + "\n".join(lines))
                vector_table = "    .long " + ",".join(
                    [*(f"module_export_{index}" for index in range(count)), "-1"]) + "\n"
                vector_bodies = "\n".join(bodies) + "\n"
                if opener:
                    entries = {key: member_symbol(f"__NOVUS_LIBRARY_{key}") for key in ("OPEN", "CLOSE")}
                    promoted_symbols.extend(entries.values())
                    glue = (CRATES / "resident/library-opener-glue.s").read_text()
                    for key, name in entries.items():
                        glue = glue.replace(f"@{key}_SYMBOL@", name)
                else:
                    glue = (CRATES / "resident/library-default-glue.s").read_text()
                field = 6 + count * 2
                interface = {}
                for _ in range(int(fields[field])):
                    interface[fields[field + 1].decode()] = fields[field + 2]
                    field += 2
                developer = output_dir / f"{package}-dev"
                shutil.rmtree(developer, ignore_errors=True)
                for relative, contents in interface.items():
                    if relative.startswith("/") or ".." in Path(relative).parts:
                        raise ValueError(f"library interface path escapes its directory: {relative}")
                    path = developer / relative
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_bytes(contents)
            extracted = temporary / "module.o"
            extracted.write_bytes(member_data)
            promoted = temporary / "module-global.o"
            # The manifest is read here; keep it out of the Amiga image.
            subprocess.run([LLVM / "llvm-objcopy", "--wildcard",
                            "--remove-section=*__NOVUS_*_MANIFEST",
                            *(f"--globalize-symbol={name}" for name in promoted_symbols),
                            extracted, promoted], check=True)
            extra_objects.append(promoted)
        if not 1 <= version <= 255 or not 0 <= revision <= 65535:
            raise ValueError("resident version must be 1..255 and revision 0..65535")
        assembly.write_text(source.read_text()
                            .replace("@NAME@", resident_name)
                            .replace("@VERSION@", str(version))
                            .replace("@REVISION@", str(revision))
                            .replace("@LIBRARY_VECTOR_TABLE@", vector_table)
                            .replace("@LIBRARY_VECTOR_BODIES@", vector_bodies) + glue)
        subprocess.run([LLVM / "llvm-mc", "-triple=m68k", "-mcpu=M68000",
                        "-filetype=obj", "-o", object_file, assembly], check=True)
        subprocess.run([LLVM / "llvm-mc", "-triple=m68k", "-mcpu=M68000",
                        "-filetype=obj", "-o", alib_object,
                        ROOT / "amiga-link/src/alib-llvm.s"], check=True)
        subprocess.run([LLVM / "ld.lld", "-m", "m68kelf", "--emit-relocs",
                        "--gc-sections", "-T", ROOT / "amiga-link/amiga.ld",
                        "-o", elf, object_file, alib_object, *extra_objects, archive], check=True)
        subprocess.run([LLVM / "llvm-amiga-hunk", elf, hunk], check=True)
        data = hunk.read_bytes()
        if struct.unpack_from(">I", data)[0] != 0x3F3 or b"\x4a\xfc" not in data:
            raise ValueError("output lacks Hunk header or resident ROMTag")
        hunk.replace(output)
        hunk.with_name(hunk.name + ".sym").replace(output.with_name(output.name + ".sym"))
    if os.name != "nt":
        output.chmod(output.stat().st_mode | 0o111)
    if kind == "datatype":
        # #[amiga_datatype] supplies the descriptor; descriptor.toml serves export_class! datatypes.
        config = descriptor_config
        if config is None:
            descriptor = project / "descriptor.toml"
            if not descriptor.is_file():
                raise FileNotFoundError(f"datatype descriptor missing: {descriptor}")
            config = tomllib.loads(descriptor.read_text())
            config["name"] = package
        descriptor_bytes = run_path(str(CRATES / "make-datatype-descriptor.py"))["build"](config)
        (output_dir / f"{package}.dtyp").write_bytes(descriptor_bytes)
    return output


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=("library", "device", "boopsi", "datatype", "rom"))
    parser.add_argument("package")
    parser.add_argument("--project-dir", type=Path,
                        help="build a resident crate outside the Novus workspace")
    args = parser.parse_args()
    try:
        print(build(args.kind, args.package, args.project_dir))
    except (FileNotFoundError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"novus resident build: {error}\n")
