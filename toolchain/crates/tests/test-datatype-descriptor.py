#!/usr/bin/env python3
"""Structural checks for the generated IFF datatype descriptor."""

import pathlib
import runpy
import struct


build = runpy.run_path(str(pathlib.Path(__file__).resolve().parents[1] /
                           "make-datatype-descriptor.py"))["build"]
config = {"name": "sample", "magic": "RUSTDT", "group": "text", "kind": "ascii"}
data = build(config)
assert data[:4] == b"FORM"
assert struct.unpack_from(">I", data, 4)[0] == len(data) - 8
assert data[8:12] == b"DTYP"
assert data[12:16] == b"NAME"
assert data[20:26] == b"sample"
header = data.index(b"DTHD") + 8
name, base, pattern, mask = struct.unpack_from(">4I", data, header)
assert data[header + name:header + name + 7] == b"sample\0"
assert data[header + base:header + base + 7] == b"sample\0"
assert data[header + pattern:header + pattern + 3] == b"#?\0"
assert data[header + mask:header + mask + 12] == b"\0R\0U\0S\0T\0D\0T"

for changes in ({"magic": ""}, {"magic": "A\0B"}, {"group": "txt"},
                {"kind": "unknown"}, {"name": "café"}):
    try:
        build(config | changes)
    except ValueError:
        pass
    else:
        raise AssertionError(f"invalid descriptor accepted: {changes}")

print("PASS datatype descriptor structure and validation")
