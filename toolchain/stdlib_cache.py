"""Make Cargo notice changes in the forked Rust library and host linker tools."""

import hashlib
import shlex
from pathlib import Path


def library_digest(library: Path) -> bytes:
    digest = hashlib.sha256()
    for path in sorted(library.rglob("*")):
        if path.is_file():
            data = path.read_bytes()
            digest.update(path.relative_to(library).as_posix().encode() + b"\0")
            digest.update(len(data).to_bytes(8, "big"))
            digest.update(data)
    return digest.digest()


def verify_packaged_source(source: Path, packaged: Path) -> None:
    if library_digest(source) != library_digest(packaged):
        raise ValueError("packaged Rust library differs from source; rebuild with build-toolchain.py rust")


def fingerprint_rustflags(environment: dict[str, str], library: Path, tools: tuple[Path, ...], *, host: bool = False) -> None:
    digest = hashlib.sha256(library_digest(library))
    for tool in tools:
        stat = tool.stat()
        digest.update(str(tool).encode() + b"\0")
        digest.update(f"{stat.st_size}:{stat.st_mtime_ns}\0".encode())
    flag = f"metadata=novus{digest.hexdigest()[:16]}"
    target = "CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUSTFLAGS"
    if not host:
        # Build scripts and their dependencies are compiled for the host by the
        # same rustc. Its version string does not change when it is rebuilt, so
        # without this Cargo reuses host artifacts built against an older std.
        environment["CARGO_UNSTABLE_HOST_CONFIG"] = "true"
        environment["CARGO_UNSTABLE_TARGET_APPLIES_TO_HOST"] = "true"
        environment["CARGO_TARGET_APPLIES_TO_HOST"] = "false"
        environment["CARGO_HOST_RUSTFLAGS"] = " ".join(part for part in
            (environment.get("CARGO_HOST_RUSTFLAGS", ""), "-C", flag) if part)
    selected = "" if host else environment.get(target, "")
    if "CARGO_ENCODED_RUSTFLAGS" in environment:
        existing = environment["CARGO_ENCODED_RUSTFLAGS"]
        environment["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(
            [*([existing] if existing else []), *shlex.split(selected), "-C", flag]
        )
    elif "RUSTFLAGS" in environment or host:
        environment["RUSTFLAGS"] = " ".join(part for part in
            (environment.get("RUSTFLAGS", environment.get("CARGO_BUILD_RUSTFLAGS", "")),
             selected, "-C", flag) if part)
    else:
        # Cargo ignores target-specific flags whenever RUSTFLAGS is set.
        environment[target] = " ".join(part for part in
            (environment.get("CARGO_BUILD_RUSTFLAGS", ""), selected, "-C", flag) if part)
