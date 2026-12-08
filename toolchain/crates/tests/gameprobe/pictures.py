#!/usr/bin/env python3
"""Writes the IFF ILBM pictures for gameprobe and the game typecheck cases.

Run with Pillow installed: python3 pictures.py. The files are committed; run
it again only to change them.
"""
import struct
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

here = Path(__file__).resolve().parent
fixtures = here.parent.parent / "amiga/typecheck/game/fixtures"


def byterun1(row):
    """Packs one row: runs of three or more repeat, the rest are literals."""
    out, at = bytearray(), 0
    while at < len(row):
        run = 1
        while at + run < len(row) and run < 128 and row[at + run] == row[at]:
            run += 1
        if run >= 3:
            out += bytes([257 - run, row[at]])
            at += run
            continue
        start = at
        at += 1
        while at < len(row) and at - start < 128 and not (at + 2 < len(row) and row[at] == row[at + 1] == row[at + 2]):
            at += 1
        out += bytes([at - start - 1]) + row[start:at]
    return bytes(out)


def chunk(name, data):
    return name + struct.pack(">I", len(data)) + data + (b"\0" if len(data) % 2 else b"")


def form(kind, chunks):
    body = kind + b"".join(chunk(name, data) for name, data in chunks)
    return b"FORM" + struct.pack(">I", len(body)) + body


def bmhd(width, height, depth, masking=0, compression=1, transparent=0):
    return struct.pack(">HHhhBBBBHBBhh", width, height, 0, 0, depth, masking, compression, 0, transparent, 10, 11, width, height)


def ilbm(image, depth, palette, camg=None, masking=0, transparent=0):
    """An ILBM of an indexed image, packed with ByteRun1."""
    width, height = image.size
    row_bytes = (width + 15) // 16 * 2
    pixels = image.load()
    body = bytearray()
    for y in range(height):
        for plane in range(depth):
            row = bytearray(row_bytes)
            for x in range(width):
                if pixels[x, y] >> plane & 1:
                    row[x // 8] |= 0x80 >> (x % 8)
            body += byterun1(bytes(row))
    chunks = [(b"BMHD", bmhd(width, height, depth, masking, 1, transparent)), (b"CMAP", bytes(c for rgb in palette for c in rgb))]
    if camg is not None:
        chunks.append((b"CAMG", struct.pack(">I", camg)))
    chunks.append((b"BODY", bytes(body)))
    return form(b"ILBM", chunks)


def rgb(value):
    return (value >> 16 & 0xFF, value >> 8 & 0xFF, value & 0xFF)


# The scene: 320 by 256, 32 colours, low resolution on the default monitor.
# Colour 0 is the sky, which the probe's Copper list paints.
SCENE = [rgb(c) for c in (
    0x000000, 0x1E5A1E, 0x3C963C, 0xFF8800, 0x404858, 0x60687A, 0x8890A4, 0xF0F0F8,
    0xFFDD33, 0xFFFFFF, 0x7A4A22, 0xA86A32, 0x2244AA, 0x4488DD, 0x88CCFF, 0xCC2244,
    0x101010, 0xEE2222, 0x000000, 0xFFFFFF, 0x202020, 0x22CCEE, 0x1144AA, 0xFFFF88,
    0x303030, 0x44EE44, 0x116611, 0xEEEEEE, 0x404040, 0xEE44EE, 0x661166, 0xFFCC00,
)]


def scene():
    image = Image.new("P", (320, 256), 0)
    draw = ImageDraw.Draw(image)
    draw.fontmode = "1"
    draw.ellipse((222, 32, 278, 88), fill=8)  # sun
    draw.polygon([(0, 200), (70, 110), (140, 200)], fill=4)
    draw.polygon([(90, 200), (180, 90), (270, 200)], fill=5)
    draw.polygon([(200, 200), (270, 130), (320, 180), (320, 200)], fill=6)
    draw.polygon([(160, 114), (180, 90), (200, 114)], fill=7)  # snow
    draw.rectangle((0, 200, 319, 235), fill=1)
    for x in range(0, 320, 16):
        draw.rectangle((x, 212, x + 7, 219), fill=2)
    draw.text((12, 8), "NOVUS", fill=9, font=ImageFont.load_default(size=40))
    for index in range(32):  # every colour, left to right
        draw.rectangle((index * 10, 236, index * 10 + 9, 255), fill=index)
    return image


# A ship to draw over the scene: 4 colours, colour 0 transparent.
SHIP = [rgb(c) for c in (0x000000, 0xCC2244, 0xFFFFFF, 0xFF8800)]


def ship():
    image = Image.new("P", (32, 16), 0)
    draw = ImageDraw.Draw(image)
    draw.polygon([(0, 8), (8, 2), (26, 4), (31, 8), (26, 12), (8, 14)], fill=1)
    draw.rectangle((10, 6, 20, 10), fill=2)
    draw.rectangle((0, 6, 3, 10), fill=3)
    return image


def logo():
    image = Image.new("P", (40, 12), 0)
    draw = ImageDraw.Draw(image)
    draw.rectangle((2, 2, 37, 9), fill=1)
    draw.rectangle((6, 4, 33, 7), fill=5)
    return image


(here / "scene.iff").write_bytes(ilbm(scene(), 5, SCENE, camg=0))
(here / "ship.iff").write_bytes(ilbm(ship(), 2, SHIP, masking=2, transparent=0))
fixtures.mkdir(parents=True, exist_ok=True)
(fixtures / "logo.iff").write_bytes(ilbm(logo(), 3, SCENE[:8], masking=2, transparent=0))
# Chunky DeluxePaint picture: not an ILBM.
(fixtures / "pbm.iff").write_bytes(form(b"PBM ", [(b"BMHD", bmhd(16, 1, 8, compression=0)), (b"BODY", bytes(16))]))
# 24-bit picture: too many planes for the Amiga's display.
(fixtures / "deep.iff").write_bytes(form(b"ILBM", [(b"BMHD", bmhd(16, 1, 24, compression=0)), (b"BODY", bytes(2 * 24))]))
# Compression method 2, which ILBM readers do not know.
(fixtures / "packed2.iff").write_bytes(form(b"ILBM", [(b"BMHD", bmhd(16, 1, 1, compression=2)), (b"CMAP", bytes(6)), (b"BODY", bytes(2))]))
