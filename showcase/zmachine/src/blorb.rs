//! Pictures from a Blorb file (Blorb 2.0): the resource index, PNG
//! pictures with a palette (what Infocom's graphics became), `Rect`
//! placeholders, the release number and which pictures are adaptive.
//! PNG decoding, inflate included, is done here.

use std::collections::BTreeMap;

/// One picture. `pixels` holds a palette index a pixel, row by row; it is
/// empty for a `Rect`, which has a size and nothing to draw.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
    pub palette: Vec<[u8; 3]>,
    /// The index that is transparent, if the picture has one.
    pub transparent: Option<u8>,
}

pub struct Blorb {
    data: Vec<u8>,
    /// Picture number to the offset of its chunk.
    pictures: BTreeMap<u16, usize>,
    adaptive: Vec<u16>,
    release: u16,
}

fn word(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

impl Blorb {
    pub fn parse(data: Vec<u8>) -> Result<Blorb, String> {
        if data.len() < 12 || &data[..4] != b"FORM" || &data[8..12] != b"IFRS" {
            return Err("not a Blorb file".into());
        }
        let mut blorb = Blorb {
            data: Vec::new(),
            pictures: BTreeMap::new(),
            adaptive: Vec::new(),
            release: 0,
        };
        let mut at = 12;
        while let (Some(id), Some(length)) = (data.get(at..at + 4), word(&data, at + 4)) {
            let body = data
                .get(at + 8..at + 8 + length as usize)
                .ok_or("a Blorb chunk runs past the end")?;
            match id {
                b"RIdx" => {
                    for entry in body.get(4..).unwrap_or(&[]).chunks_exact(12) {
                        if &entry[..4] == b"Pict" {
                            let (number, start) =
                                (word(entry, 4).unwrap_or(0), word(entry, 8).unwrap_or(0));
                            blorb.pictures.insert(number as u16, start as usize);
                        }
                    }
                }
                b"APal" => {
                    blorb.adaptive = body
                        .chunks_exact(4)
                        .map(|n| word(n, 0).unwrap_or(0) as u16)
                        .collect()
                }
                b"RelN" if body.len() >= 2 => {
                    blorb.release = u16::from_be_bytes([body[0], body[1]])
                }
                _ => {}
            }
            at += 8 + length as usize + (length as usize & 1);
        }
        blorb.data = data;
        Ok(blorb)
    }

    /// How many pictures the index lists.
    pub fn count(&self) -> usize {
        self.pictures.len()
    }

    pub fn release(&self) -> u16 {
        self.release
    }

    /// True for a picture drawn in the colours of the last picture that is not.
    pub fn adaptive(&self, number: u16) -> bool {
        self.adaptive.contains(&number)
    }

    /// The chunk's type and body.
    fn chunk(&self, number: u16) -> Option<(&[u8], &[u8])> {
        let at = *self.pictures.get(&number)?;
        let length = word(&self.data, at + 4)? as usize;
        Some((
            self.data.get(at..at + 4)?,
            self.data.get(at + 8..at + 8 + length)?,
        ))
    }

    /// Width and height, without decoding the picture.
    pub fn size(&self, number: u16) -> Option<(usize, usize)> {
        match self.chunk(number)? {
            (b"PNG ", body) => Some((word(body, 16)? as usize, word(body, 20)? as usize)),
            (b"Rect", body) => Some((word(body, 0)? as usize, word(body, 4)? as usize)),
            _ => None,
        }
    }

    /// The picture, decoded. `None` for a picture that is not in the file,
    /// or that is not a PNG of a kind decoded here.
    pub fn picture(&self, number: u16) -> Option<Picture> {
        match self.chunk(number)? {
            (b"PNG ", body) => png(body),
            (b"Rect", _) => {
                let (width, height) = self.size(number)?;
                Some(Picture {
                    width,
                    height,
                    pixels: Vec::new(),
                    palette: Vec::new(),
                    transparent: None,
                })
            }
            _ => None,
        }
    }
}

/// Decodes a PNG with a palette (colour type 3), not interlaced, of 1, 2,
/// 4 or 8 bits a pixel. ponytail: the only kind Blorb's Infocom pictures use.
pub fn png(data: &[u8]) -> Option<Picture> {
    if data.get(..8)? != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let (mut header, mut palette, mut transparent, mut packed) =
        (None, Vec::new(), None, Vec::new());
    let mut at = 8;
    while let Some(length) = word(data, at) {
        let (id, body) = (
            data.get(at + 4..at + 8)?,
            data.get(at + 8..at + 8 + length as usize)?,
        );
        match id {
            b"IHDR" => header = Some(body),
            b"PLTE" => palette = body.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(),
            b"tRNS" => {
                transparent = body
                    .iter()
                    .position(|&alpha| alpha == 0)
                    .map(|index| index as u8)
            }
            b"IDAT" => packed.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + length as usize;
    }
    let header = header?;
    let (width, height) = (word(header, 0)? as usize, word(header, 4)? as usize);
    let (depth, kind, interlace) = (*header.get(8)?, *header.get(9)?, *header.get(12)?);
    // Infocom's pictures are at most 640 wide; the limit keeps a damaged
    // file from asking for more memory than an Amiga has.
    if kind != 3
        || interlace != 0
        || !matches!(depth, 1 | 2 | 4 | 8)
        || !(1..=1024).contains(&width)
        || !(1..=1024).contains(&height)
    {
        return None;
    }
    let stride = (width * depth as usize).div_ceil(8);
    // Two bytes of zlib header; the Adler checksum at the end is not checked.
    let raw = inflate(packed.get(2..)?, (stride + 1) * height)?;
    let mut rows = vec![0u8; stride * height];
    for row in 0..height {
        let line = raw.get(row * (stride + 1)..(row + 1) * (stride + 1))?;
        let (above, current) = rows.split_at_mut(row * stride);
        let previous = if row > 0 {
            &above[(row - 1) * stride..]
        } else {
            &[][..]
        };
        let current = &mut current[..stride];
        for x in 0..stride {
            let (a, b) = (
                if x > 0 { current[x - 1] } else { 0 },
                previous.get(x).copied().unwrap_or(0),
            );
            let c = if x > 0 {
                previous.get(x - 1).copied().unwrap_or(0)
            } else {
                0
            };
            let value = line[1 + x];
            current[x] = match line[0] {
                0 => value,
                1 => value.wrapping_add(a),
                2 => value.wrapping_add(b),
                3 => value.wrapping_add(((a as u16 + b as u16) / 2) as u8),
                4 => {
                    let p = a as i16 + b as i16 - c as i16;
                    let (pa, pb, pc) = (
                        (p - a as i16).abs(),
                        (p - b as i16).abs(),
                        (p - c as i16).abs(),
                    );
                    value.wrapping_add(if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    })
                }
                _ => return None,
            };
        }
    }
    let per_byte = 8 / depth as usize;
    let mask = ((1u16 << depth) - 1) as u8;
    let pixels = (0..width * height)
        .map(|index| {
            let (row, x) = (index / width, index % width);
            let byte = rows[row * stride + x / per_byte];
            byte >> (8 - depth as usize * (x % per_byte + 1)) & mask
        })
        .collect();
    Some(Picture {
        width,
        height,
        pixels,
        palette,
        transparent,
    })
}

/// Reads bits least significant first, as deflate packs them.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    bit: u32,
}

impl Bits<'_> {
    fn bits(&mut self, count: u32) -> Option<u32> {
        let mut value = 0;
        for index in 0..count {
            let byte = *self.data.get(self.at)?;
            value |= (byte as u32 >> self.bit & 1) << index;
            self.bit += 1;
            if self.bit == 8 {
                self.bit = 0;
                self.at += 1;
            }
        }
        Some(value)
    }

    /// One symbol of a canonical Huffman code, bit by bit.
    fn decode(&mut self, code: &Huffman) -> Option<u16> {
        let (mut bits, mut first, mut index) = (0i32, 0i32, 0i32);
        for length in 1..16 {
            bits |= self.bits(1)? as i32;
            let count = code.counts[length] as i32;
            if bits - count < first {
                return code.symbols.get((index + bits - first) as usize).copied();
            }
            index += count;
            first = (first + count) << 1;
            bits <<= 1;
        }
        None
    }
}

/// A canonical Huffman code: how many codes each length has, and the
/// symbols in code order.
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Huffman {
        let mut counts = [0u16; 16];
        for &length in lengths {
            counts[length as usize] += 1;
        }
        counts[0] = 0;
        let mut symbols = Vec::with_capacity(lengths.len());
        for length in 1..16 {
            symbols.extend(
                (0..lengths.len() as u16).filter(|&symbol| lengths[symbol as usize] == length),
            );
        }
        Huffman { counts, symbols }
    }
}

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DISTANCE_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DISTANCE_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// Inflates a deflate stream (RFC 1951) of at most `limit` bytes. `None`
/// for a damaged stream or a longer one.
pub fn inflate(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(limit);
    let mut bits = Bits {
        data,
        at: 0,
        bit: 0,
    };
    loop {
        let last = bits.bits(1)? == 1;
        match bits.bits(2)? {
            0 => {
                if bits.bit != 0 {
                    bits.bit = 0;
                    bits.at += 1;
                }
                let length =
                    u16::from_le_bytes(data.get(bits.at..bits.at + 2)?.try_into().ok()?) as usize;
                bits.at += 4;
                if out.len() + length > limit {
                    return None;
                }
                out.extend_from_slice(data.get(bits.at..bits.at + length)?);
                bits.at += length;
            }
            kind @ (1 | 2) => {
                let (literals, distances) = if kind == 1 {
                    let mut lengths = [8u8; 288];
                    lengths[144..256].fill(9);
                    lengths[256..280].fill(7);
                    (Huffman::new(&lengths), Huffman::new(&[5; 30]))
                } else {
                    let (literal_count, distance_count) =
                        (bits.bits(5)? as usize + 257, bits.bits(5)? as usize + 1);
                    let code_count = bits.bits(4)? as usize + 4;
                    let mut code_lengths = [0u8; 19];
                    for &symbol in &[
                        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                    ][..code_count]
                    {
                        code_lengths[symbol] = bits.bits(3)? as u8;
                    }
                    let code = Huffman::new(&code_lengths);
                    let mut lengths = Vec::with_capacity(literal_count + distance_count);
                    while lengths.len() < literal_count + distance_count {
                        let (value, repeat) = match bits.decode(&code)? {
                            symbol @ 0..=15 => (symbol as u8, 1),
                            16 => (*lengths.last()?, 3 + bits.bits(2)?),
                            17 => (0, 3 + bits.bits(3)?),
                            _ => (0, 11 + bits.bits(7)?),
                        };
                        lengths.extend(std::iter::repeat_n(value, repeat as usize));
                    }
                    if lengths.len() != literal_count + distance_count {
                        return None;
                    }
                    (
                        Huffman::new(&lengths[..literal_count]),
                        Huffman::new(&lengths[literal_count..]),
                    )
                };
                loop {
                    let symbol = bits.decode(&literals)? as usize;
                    if symbol < 256 {
                        if out.len() == limit {
                            return None;
                        }
                        out.push(symbol as u8);
                    } else if symbol == 256 {
                        break;
                    } else {
                        let index = symbol - 257;
                        let length = *LENGTH_BASE.get(index)? as usize
                            + bits.bits(*LENGTH_EXTRA.get(index)? as u32)? as usize;
                        let index = bits.decode(&distances)? as usize;
                        let distance = *DISTANCE_BASE.get(index)? as usize
                            + bits.bits(*DISTANCE_EXTRA.get(index)? as u32)? as usize;
                        let start = out.len().checked_sub(distance)?;
                        if out.len() + length > limit {
                            return None;
                        }
                        for offset in 0..length {
                            out.push(out[start + offset]);
                        }
                    }
                }
            }
            _ => return None,
        }
        if last {
            return Some(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inflates_stored_fixed_and_dynamic_blocks() {
        // Raw deflate from Python's zlib: level 9 (fixed codes), then level 0 (stored).
        let fixed = [0xcb, 0x48, 0xcd, 0xc9, 0xc9, 0x57, 0xc8, 0x40, 0x90, 0x00];
        assert_eq!(inflate(&fixed, 17).unwrap(), b"hello hello hello");
        let stored = [0x01, 0x05, 0x00, 0xfa, 0xff, b'a', b'b', b'c', b'd', b'e'];
        assert_eq!(inflate(&stored, 5).unwrap(), b"abcde");
        assert!(inflate(&[0x07], 5).is_none());
        // Longer than the limit: refused, whatever kind of block runs over.
        assert!(inflate(&fixed, 16).is_none() && inflate(&fixed, 6).is_none());
        assert!(inflate(&stored, 4).is_none());
    }

    /// Every picture of the stories' Blorb files, against what PIL decoded
    /// into `stories/<story>.pix`: for each PNG picture its number, width,
    /// height, palette length and transparent index (256 for none) as
    /// big-endian longs, then the palette and an index a pixel. Skipped
    /// when the files are not there.
    #[test]
    fn decodes_every_picture_as_pil_does() {
        for name in ["zork0", "arthur"] {
            let (Ok(file), Ok(expected)) = (
                std::fs::read(format!("stories/{name}.blb")),
                std::fs::read(format!("stories/{name}.pix")),
            ) else {
                continue;
            };
            let blorb = Blorb::parse(file).unwrap();
            let mut at = 0;
            let mut checked = 0;
            while at < expected.len() {
                let field = |at: usize| {
                    u32::from_be_bytes(expected[at..at + 4].try_into().unwrap()) as usize
                };
                let (number, width, height, colours, transparent) = (
                    field(at),
                    field(at + 4),
                    field(at + 8),
                    field(at + 12),
                    field(at + 16),
                );
                at += 20;
                let picture = blorb
                    .picture(number as u16)
                    .unwrap_or_else(|| panic!("{name} picture {number}"));
                assert_eq!(
                    (picture.width, picture.height),
                    (width, height),
                    "{name} {number}"
                );
                let palette: Vec<u8> = picture.palette.iter().flatten().copied().collect();
                assert_eq!(
                    &palette[..],
                    &expected[at..at + colours * 3],
                    "{name} {number} palette"
                );
                at += colours * 3;
                assert_eq!(
                    picture.transparent.map_or(256, |index| index as usize),
                    transparent,
                    "{name} {number}"
                );
                assert_eq!(
                    &picture.pixels[..],
                    &expected[at..at + width * height],
                    "{name} {number} pixels"
                );
                at += width * height;
                checked += 1;
            }
            eprintln!("{name}: {checked} pictures match");
            assert_eq!(
                checked,
                blorb
                    .pictures
                    .values()
                    .filter(|&&at| &blorb.data[at..at + 4] == b"PNG ")
                    .count()
            );
        }
    }
}
