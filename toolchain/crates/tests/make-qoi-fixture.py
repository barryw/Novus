#!/usr/bin/env python3
"""Create tiny QOI image and truncated counterpart for AmigaOS tests."""

import pathlib
import sys

folder = pathlib.Path(sys.argv[1])
header = b"qoif" + (2).to_bytes(4, "big") * 2 + bytes((4, 0))
pixels = bytes((0xFF, 255, 0, 0, 255,
                0xFF, 0, 255, 0, 255,
                0xFF, 0, 0, 255, 255,
                0xFF, 255, 255, 255, 255))
(folder / "sample.qoi").write_bytes(header + pixels + bytes((0, 0, 0, 0, 0, 0, 0, 1)))
(folder / "broken.qoi").write_bytes(header + pixels[:5])
