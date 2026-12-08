# Dumps every PNG picture of a Blorb file as PIL decodes it, for the
# zmachine's blorb test: number, width, height, colours, transparent index
# (256 for none) as big-endian longs, then the palette and the pixels.
# usage: python3 pix.py stories/zork0.blb stories/zork0.pix
import struct, sys, io
from PIL import Image
data = open(sys.argv[1], 'rb').read()
out = open(sys.argv[2], 'wb')
pos = 12; chunks = {}; ridx = None
while pos + 8 <= len(data):
    cid = data[pos:pos+4]; ln = struct.unpack('>I', data[pos+4:pos+8])[0]
    chunks[pos] = (cid, ln)
    if cid == b'RIdx': ridx = data[pos+8:pos+8+ln]
    pos += 8 + ln + (ln & 1)
n = struct.unpack('>I', ridx[:4])[0]; count = 0
for i in range(n):
    u, num, start = struct.unpack('>4sII', ridx[4+12*i:16+12*i])
    cid, ln = chunks[start]
    if u != b'Pict' or cid != b'PNG ': continue
    im = Image.open(io.BytesIO(data[start+8:start+8+ln])); im.load()
    assert im.mode == 'P', im.mode
    pal = im.getpalette(rawmode='RGB')
    # PIL pads palettes: take the PLTE length from the file.
    p = data[start+8:start+8+ln]; q = 8; plte = None; trns = None
    while q < len(p):
        l = struct.unpack('>I', p[q:q+4])[0]; t = p[q+4:q+8]
        if t == b'PLTE': plte = p[q+8:q+8+l]
        if t == b'tRNS': trns = p[q+8:q+8+l]
        q += 12 + l
    colours = len(plte) // 3
    assert bytes(pal[:colours*3]) == plte
    tr = 256
    if trns is not None:
        z = [k for k, a in enumerate(trns) if a == 0]
        tr = z[0] if z else 256
    w, h = im.size
    out.write(struct.pack('>5I', num, w, h, colours, tr)); out.write(plte); out.write(im.tobytes()); count += 1
print(sys.argv[1], count, 'pictures')
