#!/usr/bin/env python3
"""Write AmigaOS IFF DTYP/DTHD descriptor from a generated project's TOML."""

import pathlib
import struct
import sys
import tomllib


def chunk(name: bytes, data: bytes) -> bytes:
    return name + struct.pack(">I", len(data)) + data + (b"\0" if len(data) & 1 else b"")


def build(config: dict) -> bytes:
    """Optional keys: pattern (file name pattern, default #?) and id (up to
    four ASCII bytes, NUL-padded, default RUST). Bytes magic may hold NUL."""
    try:
        name = config["name"].encode("ascii")
        magic = config["magic"]
        magic = magic if isinstance(magic, bytes) else magic.encode("ascii")
        group = config["group"].encode("ascii")
        kind = {"binary": 0, "ascii": 1, "iff": 2}[config["kind"]]
        pattern = config.get("pattern", "#?").encode("ascii")
        identifier = config.get("id", "RUST").encode("ascii")
    except (AttributeError, KeyError, TypeError, UnicodeEncodeError) as error:
        raise ValueError("name, magic, group, pattern, and id must be ASCII; kind must be binary, ascii, or iff") from error
    if (not name or b"\0" in name or not magic
            or (b"\0" in magic and not isinstance(config["magic"], bytes))
            or len(magic) > 64 or len(group) != 4 or b"\0" in group
            or not pattern or b"\0" in pattern
            or not identifier or len(identifier) > 4 or b"\0" in identifier):
        raise ValueError("name, magic, pattern, and id must be nonempty; magic must be at most 64 bytes; "
                         "group must be four bytes and id at most four; NUL is forbidden in text")
    mask = b"".join(struct.pack(">H", byte) for byte in magic)
    strings = name + b"\0" + name + b"\0" + pattern + b"\0"
    start = 32 + len(mask)
    header = struct.pack(">6I4H", start, start + len(name) + 1,
                         start + 2 * (len(name) + 1), 32,
                         int.from_bytes(group, "big"), int.from_bytes(identifier.ljust(4, b"\0"), "big"),
                         len(magic), 0, kind, 0)
    body = b"DTYP" + chunk(b"NAME", name) + chunk(b"DTHD", header + mask + strings)
    return b"FORM" + struct.pack(">I", len(body)) + body


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("usage: make-datatype-descriptor.py descriptor.toml output.dtyp")
    config = tomllib.loads(pathlib.Path(sys.argv[1]).read_text())
    config["name"] = pathlib.Path(sys.argv[2]).stem
    data = build(config)
    pathlib.Path(sys.argv[2]).write_bytes(data)
