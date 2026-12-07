//! The ILBM picture format, without the operating system: the `BMHD` header,
//! the colour map, the `CAMG` view mode, ByteRun1 packing, and a picture held
//! as bitplane rows. Everything here also builds and is tested on the
//! development machine.

use std::fmt;

/// A four-character chunk identifier as the number IFF stores.
pub const fn id(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}

pub const FORM: u32 = id(b"FORM");
pub const ILBM: u32 = id(b"ILBM");
pub const BMHD: u32 = id(b"BMHD");
pub const CMAP: u32 = id(b"CMAP");
pub const CAMG: u32 = id(b"CAMG");
pub const BODY: u32 = id(b"BODY");

// View mode bits of `CAMG`, from graphics/view.h.
pub const LACE: u32 = 0x0004;
pub const EXTRA_HALFBRITE: u32 = 0x0080;
pub const HAM: u32 = 0x0800;
pub const HIRES: u32 = 0x8000;
const GENLOCK_VIDEO: u32 = 0x0002;
const GENLOCK_AUDIO: u32 = 0x0100;
const EXTENDED_MODE: u32 = 0x1000;
const VP_HIDE: u32 = 0x2000;
const SPRITES: u32 = 0x4000;
/// The bits of a mode identifier that name a monitor (`MONITOR_ID_MASK`).
const MONITOR_ID_MASK: u32 = 0xFFFF_1000;

/// The deepest picture a planar Amiga bitmap holds.
pub const MAX_PLANES: u8 = 8;

/// Why a picture could not be decoded or made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The `BMHD` chunk is shorter than a header.
    ShortHeader(usize),
    /// The header says the picture has no pixels.
    Empty,
    /// More planes than a bitmap holds (24-bit pictures), or none.
    Planes(u8),
    /// A compression method other than none and ByteRun1.
    Compression(u8),
    /// A masking method the format does not define.
    Masking(u8),
    /// The form has no `BMHD` chunk before its `BODY`.
    NoHeader,
    /// The form has no `BODY` chunk.
    NoBody,
    /// The `BODY` ends before the last row.
    BodyTruncated { rows: usize, of: usize },
    /// No memory for the pixels.
    NoMemory,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::ShortHeader(size) => write!(f, "the BMHD chunk has {size} bytes, a header has {}", Header::SIZE),
            Error::Empty => f.write_str("the header describes a picture without pixels"),
            Error::Planes(planes) => write!(f, "{planes} bitplanes: only 1 to {MAX_PLANES} are supported"),
            Error::Compression(method) => write!(f, "unknown compression method {method}"),
            Error::Masking(method) => write!(f, "unknown masking method {method}"),
            Error::NoHeader => f.write_str("no BMHD chunk before the BODY"),
            Error::NoBody => f.write_str("no BODY chunk"),
            Error::BodyTruncated { rows, of } => write!(f, "the BODY ends after {rows} of {of} rows"),
            Error::NoMemory => f.write_str("not enough memory for the picture"),
        }
    }
}

impl std::error::Error for Error {}

/// How a picture marks transparent pixels (`BMHD.masking`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Masking {
    None,
    /// One more plane follows the picture's planes in every row of the `BODY`.
    HasMask,
    TransparentColour,
    Lasso,
}

/// The `BMHD` chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub width: u16,
    pub height: u16,
    pub left: i16,
    pub top: i16,
    pub planes: u8,
    pub masking: Masking,
    /// ByteRun1 when true.
    pub compressed: bool,
    pub transparent: u16,
    pub x_aspect: u8,
    pub y_aspect: u8,
    pub page_width: i16,
    pub page_height: i16,
}

impl Header {
    /// The size of the chunk.
    pub const SIZE: usize = 20;

    /// A header for a picture of this size with square-ish low resolution pixels.
    pub fn new(width: u16, height: u16, planes: u8) -> Header {
        Header {
            width,
            height,
            left: 0,
            top: 0,
            planes,
            masking: Masking::None,
            compressed: true,
            transparent: 0,
            x_aspect: 10,
            y_aspect: 11,
            page_width: width.min(i16::MAX as u16) as i16,
            page_height: height.min(i16::MAX as u16) as i16,
        }
    }

    pub fn parse(chunk: &[u8]) -> Result<Header, Error> {
        if chunk.len() < Header::SIZE {
            return Err(Error::ShortHeader(chunk.len()));
        }
        let word = |at: usize| u16::from_be_bytes([chunk[at], chunk[at + 1]]);
        let header = Header {
            width: word(0),
            height: word(2),
            left: word(4) as i16,
            top: word(6) as i16,
            planes: chunk[8],
            masking: match chunk[9] {
                0 => Masking::None,
                1 => Masking::HasMask,
                2 => Masking::TransparentColour,
                3 => Masking::Lasso,
                other => return Err(Error::Masking(other)),
            },
            compressed: match chunk[10] {
                0 => false,
                1 => true,
                other => return Err(Error::Compression(other)),
            },
            transparent: word(12),
            x_aspect: chunk[14],
            y_aspect: chunk[15],
            page_width: word(16) as i16,
            page_height: word(18) as i16,
        };
        if header.width == 0 || header.height == 0 {
            return Err(Error::Empty);
        }
        if header.planes == 0 || header.planes > MAX_PLANES {
            return Err(Error::Planes(header.planes));
        }
        Ok(header)
    }

    pub fn to_bytes(&self) -> [u8; Header::SIZE] {
        let mut chunk = [0u8; Header::SIZE];
        chunk[0..2].copy_from_slice(&self.width.to_be_bytes());
        chunk[2..4].copy_from_slice(&self.height.to_be_bytes());
        chunk[4..6].copy_from_slice(&self.left.to_be_bytes());
        chunk[6..8].copy_from_slice(&self.top.to_be_bytes());
        chunk[8] = self.planes;
        chunk[9] = self.masking as u8;
        chunk[10] = self.compressed as u8;
        chunk[12..14].copy_from_slice(&self.transparent.to_be_bytes());
        chunk[14] = self.x_aspect;
        chunk[15] = self.y_aspect;
        chunk[16..18].copy_from_slice(&self.page_width.to_be_bytes());
        chunk[18..20].copy_from_slice(&self.page_height.to_be_bytes());
        chunk
    }

    /// Bytes in one row of one plane: the width rounded up to whole words.
    pub fn row_bytes(&self) -> usize {
        row_bytes(self.width)
    }

    /// Planes in each row of the `BODY`: the picture's and the mask's.
    fn body_planes(&self) -> usize {
        self.planes as usize + (self.masking == Masking::HasMask) as usize
    }
}

/// Bytes in one row of one plane of a picture this wide.
pub fn row_bytes(width: u16) -> usize {
    (width as usize + 15) / 16 * 2
}

/// A colour: red, green and blue, eight bits each.
pub type Rgb = [u8; 3];

/// The colours of a `CMAP` chunk. Old programs wrote four-bit colours in the
/// high half of each byte; such a map is scaled so that white is white.
pub fn palette_from_cmap(chunk: &[u8]) -> Vec<Rgb> {
    let four_bit = chunk.iter().all(|byte| byte & 0x0F == 0);
    let scale = |byte: u8| if four_bit { byte | byte >> 4 } else { byte };
    chunk.chunks_exact(3).take(256).map(|rgb| [scale(rgb[0]), scale(rgb[1]), scale(rgb[2])]).collect()
}

/// A `CMAP` chunk of these colours.
pub fn cmap_from_palette(palette: &[Rgb]) -> Vec<u8> {
    palette.iter().flatten().copied().collect()
}

/// The view mode a `CAMG` chunk asks for, without what must not reach a
/// display: junk in the upper word, which early programs left there, and, in
/// a mode from before the display database, the bits that are not about the
/// picture (sprites, genlock, a hidden viewport).
pub fn sanitize_camg(camg: u32) -> u32 {
    let mut mode = camg;
    if mode & 0xFFFF_0000 != 0 && mode & EXTENDED_MODE == 0 {
        mode &= 0xFFFF;
    }
    if mode & MONITOR_ID_MASK == 0 {
        mode &= !(SPRITES | VP_HIDE | GENLOCK_AUDIO | GENLOCK_VIDEO);
    }
    mode
}

/// The view mode to assume for a picture without a `CAMG` chunk: high
/// resolution and interlace from its size, and for six planes hold-and-modify
/// or half-brite, whichever its number of colours fits.
pub fn guess_camg(header: &Header, colours: usize) -> u32 {
    let mut mode = 0;
    if header.width > 400 {
        mode |= HIRES;
    }
    if header.height > 300 {
        mode |= LACE;
    }
    if header.planes == 6 {
        mode |= if colours > 16 { EXTRA_HALFBRITE } else { HAM };
    }
    mode
}

/// Unpacks ByteRun1 data into `out`, as much as fills it. Returns how many
/// bytes of `out` were filled: fewer when the data ends early.
pub fn unpack(mut packed: &[u8], out: &mut [u8]) -> usize {
    let mut filled = 0;
    while filled < out.len() {
        let [control, rest @ ..] = packed else { break };
        let room = out.len() - filled;
        match *control as i8 {
            -128 => packed = rest,
            count @ 0.. => {
                let count = count as usize + 1;
                let take = count.min(room).min(rest.len());
                out[filled..filled + take].copy_from_slice(&rest[..take]);
                filled += take;
                if take < count.min(room) {
                    break;
                }
                packed = &rest[take..];
            }
            count => {
                let [byte, rest @ ..] = rest else { break };
                let take = (1 - count as isize) as usize;
                let take = take.min(room);
                out[filled..filled + take].fill(*byte);
                filled += take;
                packed = rest;
            }
        }
    }
    filled
}

/// Appends one row packed with ByteRun1 to `out`.
pub fn pack_row(row: &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
    // The worst case is all literals: one more byte for every 128.
    out.try_reserve(row.len() + row.len() / 128 + 2).map_err(|_| Error::NoMemory)?;
    let mut at = 0;
    while at < row.len() {
        let mut run = 1;
        while at + run < row.len() && run < 128 && row[at + run] == row[at] {
            run += 1;
        }
        // A run of two is left to the literal around it: alone it saves nothing.
        if run >= 3 {
            out.push((257 - run) as u8);
            out.push(row[at]);
            at += run;
            continue;
        }
        let start = at;
        at += 1;
        // A literal ends where a run of three starts: shorter runs do not pay.
        while at < row.len() && at - start < 128 && !(at + 2 < row.len() && row[at] == row[at + 1] && row[at] == row[at + 2]) {
            at += 1;
        }
        out.push((at - start - 1) as u8);
        out.extend_from_slice(&row[start..at]);
    }
    Ok(())
}

/// A picture in memory: its header, colours and view mode, and its pixels as
/// bitplane rows in the order an unpacked `BODY` has them (row by row, plane
/// by plane), without a mask plane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub header: Header,
    pub palette: Vec<Rgb>,
    /// The `CAMG` chunk as it was in the file, if it had one.
    pub camg: Option<u32>,
    rows: Vec<u8>,
}

impl Picture {
    /// A picture of colour 0 everywhere.
    pub fn new(header: Header) -> Result<Picture, Error> {
        if header.width == 0 || header.height == 0 {
            return Err(Error::Empty);
        }
        if header.planes == 0 || header.planes > MAX_PLANES {
            return Err(Error::Planes(header.planes));
        }
        let header = Header { masking: if header.masking == Masking::HasMask { Masking::None } else { header.masking }, ..header };
        let size = header.height as usize * header.planes as usize * header.row_bytes();
        let mut rows = Vec::new();
        rows.try_reserve_exact(size).map_err(|_| Error::NoMemory)?;
        rows.resize(size, 0);
        Ok(Picture { header, palette: Vec::new(), camg: None, rows })
    }

    /// Decodes the `BODY` of a form whose `BMHD` is `header`. A mask plane is
    /// skipped; the picture's header then says it has none.
    pub fn decode(header: Header, palette: Vec<Rgb>, camg: Option<u32>, body: &[u8]) -> Result<Picture, Error> {
        let mut picture = Picture::new(header)?;
        picture.palette = palette;
        picture.camg = camg;
        let row = header.row_bytes();
        let (planes, body_planes) = (header.planes as usize, header.body_planes());
        let height = header.height as usize;
        let body_row = body_planes * row;
        let truncated = |bytes: usize| Error::BodyTruncated { rows: bytes / body_row, of: height };
        if body_planes == planes && !header.compressed {
            let size = picture.rows.len();
            let data = body.get(..size).ok_or(truncated(body.len()))?;
            picture.rows.copy_from_slice(data);
            return Ok(picture);
        }
        // Unpacked as one stream: some programs let a run cross a row's end.
        let mut unpacked = Vec::new();
        let total = height * body_row;
        unpacked.try_reserve_exact(total).map_err(|_| Error::NoMemory)?;
        unpacked.resize(total, 0);
        let filled = if header.compressed {
            unpack(body, &mut unpacked)
        } else {
            let filled = body.len().min(total);
            unpacked[..filled].copy_from_slice(&body[..filled]);
            filled
        };
        if filled < total {
            return Err(truncated(filled));
        }
        for (source, target) in unpacked.chunks_exact(body_row).zip(picture.rows.chunks_exact_mut(planes * row)) {
            target.copy_from_slice(&source[..planes * row]);
        }
        Ok(picture)
    }

    /// The `BODY` chunk of this picture: every row of every plane packed with
    /// ByteRun1, or as it is when the header says uncompressed.
    pub fn encode_body(&self) -> Result<Vec<u8>, Error> {
        let mut body = Vec::new();
        if !self.header.compressed {
            body.try_reserve_exact(self.rows.len()).map_err(|_| Error::NoMemory)?;
            body.extend_from_slice(&self.rows);
            return Ok(body);
        }
        for row in self.rows.chunks_exact(self.header.row_bytes()) {
            pack_row(row, &mut body)?;
        }
        Ok(body)
    }

    /// One row of one plane.
    pub fn row(&self, y: usize, plane: usize) -> &[u8] {
        let row = self.header.row_bytes();
        let start = (y * self.header.planes as usize + plane) * row;
        &self.rows[start..start + row]
    }

    /// One row of one plane, to write.
    pub fn row_mut(&mut self, y: usize, plane: usize) -> &mut [u8] {
        let row = self.header.row_bytes();
        let start = (y * self.header.planes as usize + plane) * row;
        &mut self.rows[start..start + row]
    }

    /// The colour number of a pixel.
    pub fn pixel(&self, x: usize, y: usize) -> u8 {
        (0..self.header.planes as usize).fold(0, |value, plane| value | (self.row(y, plane)[x / 8] >> (7 - x % 8) & 1) << plane)
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, value: u8) {
        for plane in 0..self.header.planes as usize {
            let bit = 0x80 >> (x % 8);
            let byte = &mut self.row_mut(y, plane)[x / 8];
            *byte = if value >> plane & 1 != 0 { *byte | bit } else { *byte & !bit };
        }
    }

    /// The view mode to show the picture in: its `CAMG` made safe, or a guess.
    pub fn view_mode(&self) -> u32 {
        self.camg.map_or_else(|| guess_camg(&self.header, self.palette.len()), sanitize_camg)
    }

    /// How many palette entries the display uses: the registers of the
    /// picture's planes, 32 in half-brite and 16 or 64 in hold-and-modify.
    pub fn registers(&self) -> usize {
        let mode = self.view_mode();
        let planes = self.header.planes as u32;
        let registers = if mode & HAM != 0 {
            1 << planes.saturating_sub(2)
        } else if mode & EXTRA_HALFBRITE != 0 {
            32
        } else {
            1 << planes
        };
        registers.min(self.palette.len())
    }

    /// True when both hold the same pixels, bit for bit, padding excluded.
    pub fn same_pixels(&self, other: &Picture) -> bool {
        let (width, height, planes) = (self.header.width, self.header.height, self.header.planes);
        if (width, height, planes) != (other.header.width, other.header.height, other.header.planes) {
            return false;
        }
        let whole = width as usize / 8;
        let tail = (0xFF00u16 >> (width % 8)) as u8;
        (0..height as usize).all(|y| {
            (0..planes as usize).all(|plane| {
                let (a, b) = (self.row(y, plane), other.row(y, plane));
                a[..whole] == b[..whole] && (tail == 0 || (a[whole] ^ b[whole]) & tail == 0)
            })
        })
    }
}

/// A picture made by rule, for the self test: a frame of the last colour,
/// bands that pack well and a pattern that does not, and a palette whose
/// colours all differ in their upper four bits.
pub fn test_picture(width: u16, height: u16, planes: u8, camg: Option<u32>) -> Result<Picture, Error> {
    let mut picture = Picture::new(Header::new(width, height, planes))?;
    picture.camg = camg;
    let last = ((1u16 << planes) - 1) as u8;
    for y in 0..height as usize {
        for x in 0..width as usize {
            let edge = x == 0 || y == 0 || x == width as usize - 1 || y == height as usize - 1;
            let value = if edge {
                last as usize
            } else if y % 16 < 8 {
                x / 8 + y / 8
            } else {
                (x * 7 + y * 13) ^ (x >> 2)
            };
            picture.set_pixel(x, y, value as u8 & last);
        }
    }
    let colours = match camg {
        Some(mode) if mode & HAM != 0 => 1usize << (planes - 2),
        Some(mode) if mode & EXTRA_HALFBRITE != 0 => 32,
        _ => 1 << planes,
    };
    picture.palette = (0..colours).map(|i| [(i & 15) as u8 * 17, ((i * 5 + 3 + (i >> 4)) & 15) as u8 * 17, ((i >> 4) * 3 + (i >> 2) & 15) as u8 * 17]).collect();
    Ok(picture)
}

/// An IFF form of this type made of these chunks, as bytes. The self test
/// writes damaged files with it.
pub fn form(form_type: u32, chunks: &[(u32, &[u8])]) -> Vec<u8> {
    let mut content = form_type.to_be_bytes().to_vec();
    for (id, data) in chunks {
        content.extend_from_slice(&id.to_be_bytes());
        content.extend_from_slice(&(data.len() as u32).to_be_bytes());
        content.extend_from_slice(data);
        if data.len() % 2 == 1 {
            content.push(0);
        }
    }
    let mut file = FORM.to_be_bytes().to_vec();
    file.extend_from_slice(&(content.len() as u32).to_be_bytes());
    file.extend_from_slice(&content);
    file
}

/// What `--info` prints about a picture file.
pub struct Report<'a> {
    pub name: &'a str,
    /// What kind of file it was read as, such as `IFF ILBM`.
    pub kind: &'a str,
    pub file_size: Option<u32>,
    /// The header as the file has it, mask and compression included.
    pub header: Header,
    pub picture: &'a Picture,
    pub body_size: Option<usize>,
}

impl fmt::Display for Report<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let header = &self.header;
        writeln!(f, "{}: {}", self.name, self.kind)?;
        if let Some(size) = self.file_size {
            writeln!(f, "  File size    {size} bytes")?;
        }
        writeln!(f, "  Size         {} x {} pixels at ({}, {})", header.width, header.height, header.left, header.top)?;
        writeln!(f, "  Page         {} x {}, pixel aspect {}:{}", header.page_width, header.page_height, header.x_aspect, header.y_aspect)?;
        writeln!(f, "  Planes       {} ({} colours)", header.planes, 1u32 << header.planes)?;
        let masking = match header.masking {
            Masking::None => "none".to_string(),
            Masking::HasMask => "mask plane (skipped)".to_string(),
            Masking::TransparentColour => format!("transparent colour {}", header.transparent),
            Masking::Lasso => format!("lasso, colour {}", header.transparent),
        };
        writeln!(f, "  Masking      {masking}")?;
        let unpacked = header.height as usize * header.body_planes() * header.row_bytes();
        match (self.body_size, header.compressed) {
            (Some(size), true) => writeln!(f, "  Body         {size} bytes ByteRun1, {unpacked} unpacked ({}%)", size as u64 * 100 / unpacked as u64)?,
            (Some(size), false) => writeln!(f, "  Body         {size} bytes, not compressed")?,
            (None, _) => {}
        }
        writeln!(f, "  Palette      {} colours, {} used by the display", self.picture.palette.len(), self.picture.registers())?;
        let mode = self.picture.view_mode();
        let mut flags = Vec::new();
        for (bit, name) in [(HIRES, "HIRES"), (LACE, "LACE"), (HAM, "HAM"), (EXTRA_HALFBRITE, "EHB")] {
            if mode & bit != 0 {
                flags.push(name);
            }
        }
        let flags = if flags.is_empty() { "LORES".to_string() } else { flags.join(" ") };
        match self.picture.camg {
            Some(camg) if camg == mode => write!(f, "  View mode    {mode:#010x} {flags} (CAMG)"),
            Some(camg) => write!(f, "  View mode    {mode:#010x} {flags} (CAMG {camg:#010x}, cleaned)"),
            None => write!(f, "  View mode    {mode:#010x} {flags} (no CAMG: guessed)"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_round_trip() {
        let mut header = Header::new(321, 200, 5);
        header.masking = Masking::TransparentColour;
        header.transparent = 7;
        assert_eq!(Header::parse(&header.to_bytes()), Ok(header));
        assert_eq!(header.row_bytes(), 42);
        assert_eq!(Header::parse(&[0; 19]), Err(Error::ShortHeader(19)));
        let mut bytes = header.to_bytes();
        bytes[8] = 24;
        assert_eq!(Header::parse(&bytes), Err(Error::Planes(24)));
        bytes[8] = 0;
        assert_eq!(Header::parse(&bytes), Err(Error::Planes(0)));
        bytes[8] = 4;
        bytes[10] = 2;
        assert_eq!(Header::parse(&bytes), Err(Error::Compression(2)));
        bytes[10] = 1;
        bytes[0..2].fill(0);
        assert_eq!(Header::parse(&bytes), Err(Error::Empty));
    }

    #[test]
    fn byte_run_known_vector() {
        // The example of the ILBM specification.
        let packed = [0xFE, 0xAA, 0x02, 0x80, 0x00, 0x2A, 0xFD, 0xAA, 0x03, 0x80, 0x00, 0x2A, 0x22, 0xF7, 0xAA];
        let plain = [0xAA, 0xAA, 0xAA, 0x80, 0x00, 0x2A, 0xAA, 0xAA, 0xAA, 0xAA, 0x80, 0x00, 0x2A, 0x22, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA];
        let mut out = [0u8; 24];
        assert_eq!(unpack(&packed, &mut out), 24);
        assert_eq!(out, plain);
        let mut again = Vec::new();
        pack_row(&plain, &mut again).unwrap();
        let mut out = [0u8; 24];
        assert_eq!(unpack(&again, &mut out), 24);
        assert_eq!(out, plain);
        assert!(again.len() <= packed.len());
    }

    #[test]
    fn byte_run_edges() {
        for row in [&[][..], &[1], &[1, 1], &[1, 2], &[1, 1, 2], &[1, 2, 2], &[0; 128], &[0; 129], &[7; 300]] {
            let mut packed = Vec::new();
            pack_row(row, &mut packed).unwrap();
            let mut out = vec![0xEE; row.len()];
            assert_eq!(unpack(&packed, &mut out), row.len());
            assert_eq!(out, row);
        }
        let noise: Vec<u8> = (0..1000u32).map(|i| (i * i / 7 % 5) as u8).collect();
        let mut packed = Vec::new();
        pack_row(&noise, &mut packed).unwrap();
        let mut out = vec![0; noise.len()];
        assert_eq!(unpack(&packed, &mut out), noise.len());
        assert_eq!(out, noise);
        // Data that ends early fills less; a no-op byte is skipped.
        let mut out = [0u8; 8];
        assert_eq!(unpack(&[0x80, 0x03, 1, 2], &mut out), 2);
        assert_eq!(unpack(&[0xFD], &mut out), 0);
        assert_eq!(unpack(&[0x81, 9, 0x00, 5], &mut out), 8);
        assert_eq!(out, [9; 8]);
    }

    #[test]
    fn pictures_round_trip() {
        for (width, height, planes) in [(1, 1, 1), (37, 21, 1), (320, 200, 4), (123, 67, 5), (61, 33, 8), (17, 9, 6)] {
            let picture = test_picture(width, height, planes, None).unwrap();
            assert_eq!(picture.pixel(0, 0), ((1u16 << planes) - 1) as u8);
            let body = picture.encode_body().unwrap();
            let decoded = Picture::decode(picture.header, picture.palette.clone(), None, &body).unwrap();
            assert_eq!(decoded, picture);
            assert!(decoded.same_pixels(&picture));
            let plain = Picture { header: Header { compressed: false, ..picture.header }, ..picture.clone() };
            let decoded = Picture::decode(plain.header, plain.palette.clone(), None, &plain.encode_body().unwrap()).unwrap();
            assert_eq!(decoded, plain);
            if height > 2 {
                let cut = Picture::decode(picture.header, Vec::new(), None, &body[..body.len() / 2]);
                assert!(matches!(cut, Err(Error::BodyTruncated { .. })), "{cut:?}");
            }
        }
    }

    #[test]
    fn mask_plane_is_skipped() {
        let picture = test_picture(20, 4, 2, None).unwrap();
        let mut body = Vec::new();
        for y in 0..4 {
            for plane in 0..2 {
                pack_row(picture.row(y, plane), &mut body).unwrap();
            }
            pack_row(&[0xFF; 4], &mut body).unwrap();
        }
        let header = Header { masking: Masking::HasMask, ..picture.header };
        let decoded = Picture::decode(header, picture.palette.clone(), None, &body).unwrap();
        assert_eq!(decoded, picture);
    }

    #[test]
    fn pixels_and_padding() {
        let mut a = Picture::new(Header::new(13, 2, 3)).unwrap();
        a.set_pixel(12, 1, 5);
        assert_eq!(a.pixel(12, 1), 5);
        assert_eq!(a.pixel(11, 1), 0);
        let mut b = a.clone();
        b.row_mut(0, 0)[1] |= 0x07;
        assert!(a.same_pixels(&b));
        b.set_pixel(12, 0, 1);
        assert!(!a.same_pixels(&b));
    }

    #[test]
    fn view_modes() {
        assert_eq!(sanitize_camg(0x0000_8004), HIRES | LACE);
        assert_eq!(sanitize_camg(0x1234_0800), HAM);
        assert_eq!(sanitize_camg(0x0000_4802), HAM);
        assert_eq!(sanitize_camg(0x0002_9004), 0x0002_9004);
        let wide = Header::new(640, 512, 4);
        assert_eq!(guess_camg(&wide, 16), HIRES | LACE);
        let six = Header::new(320, 200, 6);
        assert_eq!(guess_camg(&six, 16), HAM);
        assert_eq!(guess_camg(&six, 32), EXTRA_HALFBRITE);
        let ham = test_picture(16, 16, 6, Some(HAM)).unwrap();
        assert_eq!(ham.registers(), 16);
        let ehb = test_picture(16, 16, 6, Some(EXTRA_HALFBRITE)).unwrap();
        assert_eq!(ehb.registers(), 32);
    }

    #[test]
    fn palettes() {
        assert_eq!(palette_from_cmap(&[0xF0, 0x00, 0xA0, 0x10, 0x20]), vec![[0xFF, 0x00, 0xAA]]);
        assert_eq!(palette_from_cmap(&[0xF0, 0x01, 0xA0]), vec![[0xF0, 0x01, 0xA0]]);
        let palette = test_picture(8, 8, 5, None).unwrap().palette;
        assert_eq!(palette_from_cmap(&cmap_from_palette(&palette)), palette);
        for planes in [1, 4, 5, 8] {
            let palette = test_picture(8, 8, planes, None).unwrap().palette;
            let mut high: Vec<_> = palette.iter().map(|rgb| rgb.map(|part| part >> 4)).collect();
            high.sort();
            high.dedup();
            assert_eq!(high.len(), palette.len(), "{planes} planes");
        }
    }

    #[test]
    fn forms_and_reports() {
        let file = form(ILBM, &[(BMHD, &[1, 2, 3])]);
        assert_eq!(&file[..12], b"FORM\0\0\0\x10ILBM");
        assert_eq!(file.len(), 24);
        let picture = test_picture(37, 21, 1, None).unwrap();
        let report = Report { name: "a.iff", kind: "IFF ILBM", file_size: Some(100), header: picture.header, picture: &picture, body_size: Some(50) };
        let text = report.to_string();
        assert!(text.contains("37 x 21") && text.contains("LORES (no CAMG: guessed)") && text.contains("2 colours, 2 used"), "{text}");
    }
}
