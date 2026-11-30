"""Make Cargo notice changes in the forked Rust library and host linker tools."""

import hashlib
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


def fingerprint_rustflags(environment: dict[str, str], library: Path, tools: tuple[Path, ...]) -> None:
    digest = hashlib.sha256(library_digest(library))
    for tool in tools:
        stat = tool.stat()
        digest.update(str(tool).encode() + b"\0")
        digest.update(f"{stat.st_size}:{stat.st_mtime_ns}\0".encode())
    flag = f"metadata=novus{digest.hexdigest()[:16]}"
    if "CARGO_ENCODED_RUSTFLAGS" in environment:
        existing = environment["CARGO_ENCODED_RUSTFLAGS"]
        environment["CARGO_ENCODED_RUSTFLAGS"] = f"{existing + chr(31) if existing else ''}-C\x1f{flag}"
    else:
        environment["RUSTFLAGS"] = f"{environment.get('RUSTFLAGS', '')} -C {flag}".strip()
