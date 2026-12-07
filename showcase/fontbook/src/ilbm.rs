//! IFF ILBM pictures: the header and the compressed body as plain data,
//! and, on AmigaOS, writing and reading the file with iffparse.library.

/// The `BMHD` chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bmhd {
    pub width: u16,
    pub height: u16,
    pub planes: u8,
    /// 1 for ByteRun1.
    pub compression: u8,
    pub x_aspect: u8,
    pub y_aspect: u8,
}

impl Bmhd {
    pub const SIZE: usize = 20;

    pub fn to_bytes(self) -> [u8; Self::SIZE] {
        let mut bytes = [0; Self::SIZE];
        bytes[0..2].copy_from_slice(&self.width.to_be_bytes());
        bytes[2..4].copy_from_slice(&self.height.to_be_bytes());
        bytes[8] = self.planes;
        bytes[10] = self.compression;
        bytes[14] = self.x_aspect;
        bytes[15] = self.y_aspect;
        // The page is the picture.
        bytes[16..18].copy_from_slice(&self.width.to_be_bytes());
        bytes[18..20].copy_from_slice(&self.height.to_be_bytes());
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        (bytes.len() >= Self::SIZE).then(|| Self {
            width: u16::from_be_bytes([bytes[0], bytes[1]]),
            height: u16::from_be_bytes([bytes[2], bytes[3]]),
            planes: bytes[8],
            compression: bytes[10],
            x_aspect: bytes[14],
            y_aspect: bytes[15],
        })
    }
}

/// A planar picture copied out of a bitmap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u16,
    pub height: u16,
    /// One vector for each plane: `height` rows of [`Picture::row_bytes`] bytes.
    pub planes: Vec<Vec<u8>>,
    /// Red, green and blue for each pen.
    pub palette: Vec<[u8; 3]>,
}

impl Picture {
    /// Bytes in a row of one plane: the width rounded up to 16 pixels.
    pub fn row_bytes(&self) -> usize {
        (self.width as usize).div_ceil(16) * 2
    }

    /// The pen number of one pixel; `None` outside the picture.
    pub fn pixel(&self, x: u16, y: u16) -> Option<u8> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let offset = y as usize * self.row_bytes() + x as usize / 8;
        let mut pen = 0;
        for (plane, bytes) in self.planes.iter().enumerate() {
            pen |= (*bytes.get(offset)? >> (7 - x % 8) & 1) << plane;
        }
        Some(pen)
    }

    /// How many pixels are not pen `background`.
    pub fn count_not(&self, background: u8) -> usize {
        (0..self.height).map(|y| (0..self.width).filter(|&x| self.pixel(x, y) != Some(background)).count()).sum()
    }

    pub fn header(&self) -> Bmhd {
        Bmhd { width: self.width, height: self.height, planes: self.planes.len() as u8, compression: 1, x_aspect: 1, y_aspect: 1 }
    }

    /// The `CMAP` chunk.
    pub fn colour_map(&self) -> Vec<u8> {
        self.palette.iter().flatten().copied().collect()
    }

    /// The `BODY` chunk: for each row, each plane's row, ByteRun1 compressed.
    pub fn body(&self) -> Vec<u8> {
        let row = self.row_bytes();
        let mut body = Vec::new();
        for y in 0..self.height as usize {
            for plane in &self.planes {
                pack_row(&plane[y * row..(y + 1) * row], &mut body);
            }
        }
        body
    }
}

/// ByteRun1: a count byte `n` of 0 to 127 is followed by `n + 1` literal
/// bytes; one of -1 to -127 by a byte to repeat `1 - n` times.
pub fn pack_row(row: &[u8], out: &mut Vec<u8>) {
    let mut at = 0;
    while at < row.len() {
        let run = row[at..].iter().take(128).take_while(|&&byte| byte == row[at]).count();
        if run >= 2 {
            out.extend([(1 - run as i32) as u8, row[at]]);
            at += run;
            continue;
        }
        // Literal bytes up to the next run of three, which is worth breaking for.
        let mut end = at + 1;
        while end < row.len() && end - at < 128 && !(end + 2 < row.len() && row[end] == row[end + 1] && row[end] == row[end + 2]) {
            end += 1;
        }
        out.push((end - at - 1) as u8);
        out.extend(&row[at..end]);
        at = end;
    }
}

#[cfg(target_os = "amigaos")]
pub use amiga::{read_header, write};

#[cfg(target_os = "amigaos")]
mod amiga {
    use super::{Bmhd, Picture};
    use amiga_sys::dos::OpenMode;
    use amiga_sys::iffparse::{Control, Mode};
    use amiga_sys::{Dos, Iffparse};
    use std::ffi::CStr;

    const fn id(name: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*name)
    }
    const ILBM: u32 = id(b"ILBM");
    const FORM: u32 = id(b"FORM");
    const BMHD: u32 = id(b"BMHD");

    /// Writes `picture` to `path` as `FORM ILBM` with `BMHD`, `CMAP` and `BODY`.
    pub fn write(dos: &Dos, iffparse: &Iffparse, path: &CStr, picture: &Picture) -> Result<(), String> {
        let name = path.to_string_lossy();
        let file = dos.Open(path, OpenMode::New).map_err(|error| format!("cannot create {name}: {error}"))?;
        let written = (|| {
            let mut iff = iffparse.AllocIFF().ok_or(amiga_sys::iffparse::Error::NOMEM)?;
            iffparse.InitIFFasDOS(&mut iff, &file)?;
            iffparse.OpenIFF(&mut iff, Mode::Write)?;
            iffparse.PushChunk(&mut iff, ILBM, FORM, None)?;
            let chunks = [(BMHD, picture.header().to_bytes().to_vec()), (id(b"CMAP"), picture.colour_map()), (id(b"BODY"), picture.body())];
            for (chunk, bytes) in chunks {
                iffparse.PushChunk(&mut iff, ILBM, chunk, Some(bytes.len() as u32))?;
                if iffparse.WriteChunkBytes(&iff, &bytes)? != bytes.len() {
                    return Err(amiga_sys::iffparse::Error::WRITE);
                }
                iffparse.PopChunk(&mut iff)?;
            }
            iffparse.PopChunk(&mut iff)?;
            iffparse.CloseIFF(&mut iff);
            Ok(())
        })();
        // The file is closed after the IFF handle, and a failed close is a failed write.
        let closed = dos.Close(file);
        written.map_err(|error: amiga_sys::iffparse::Error| format!("cannot write {name}: {error}"))?;
        closed.map_err(|error| format!("cannot write {name}: {error}"))
    }

    /// Reads the `BMHD` of the ILBM picture at `path`.
    pub fn read_header(dos: &Dos, iffparse: &Iffparse, path: &CStr) -> Result<Bmhd, String> {
        let name = path.to_string_lossy();
        let file = dos.Open(path, OpenMode::Old).map_err(|error| format!("cannot open {name}: {error}"))?;
        let header = (|| {
            let mut iff = iffparse.AllocIFF().ok_or(amiga_sys::iffparse::Error::NOMEM)?;
            iffparse.InitIFFasDOS(&mut iff, &file)?;
            iffparse.OpenIFF(&mut iff, Mode::Read)?;
            iffparse.PropChunk(&mut iff, ILBM, BMHD)?;
            iffparse.StopChunk(&mut iff, ILBM, id(b"BODY"))?;
            iffparse.ParseIFF(&mut iff, Control::Scan)?;
            Ok(iffparse.FindProp(&iff, ILBM, BMHD).and_then(Bmhd::from_bytes))
        })();
        match header {
            Ok(Some(header)) => Ok(header),
            Ok(None) => Err(format!("{name} has no BMHD chunk")),
            Err::<_, amiga_sys::iffparse::Error>(error) => Err(format!("{name} is not an ILBM picture: {error}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unpack(mut packed: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        while let [count, rest @ ..] = packed {
            let count = *count as i8;
            if count >= 0 {
                let (literal, rest) = rest.split_at(count as usize + 1);
                out.extend(literal);
                packed = rest;
            } else {
                out.extend(std::iter::repeat_n(rest[0], (1 - count as isize) as usize));
                packed = &rest[1..];
            }
        }
        out
    }

    #[test]
    fn byterun1_round_trips() {
        let long_run = vec![7u8; 300];
        let mixed: Vec<u8> = (0..400u32).map(|n| if n % 50 < 20 { 0 } else { (n * 7) as u8 }).collect();
        for row in [&b""[..], b"a", b"aa", b"abc", b"aabbbcdddd", &long_run, &mixed] {
            let mut packed = Vec::new();
            pack_row(row, &mut packed);
            assert_eq!(unpack(&packed), row);
        }
        let mut packed = Vec::new();
        pack_row(&[0; 40], &mut packed);
        assert_eq!(packed, [(-39i8) as u8, 0]);
    }

    #[test]
    fn header_round_trips() {
        let header = Bmhd { width: 320, height: 200, planes: 3, compression: 1, x_aspect: 1, y_aspect: 1 };
        let bytes = header.to_bytes();
        assert_eq!(&bytes[..4], [1, 64, 0, 200]);
        assert_eq!(Bmhd::from_bytes(&bytes), Some(header));
        assert_eq!(Bmhd::from_bytes(&bytes[..19]), None);
    }

    #[test]
    fn pixels_are_read_from_planes() {
        // 17 pixels wide: four bytes a row. Pixel (16, 1) has pen 3, pixel (0, 0) pen 2.
        let picture = Picture { width: 17, height: 2, planes: vec![vec![0, 0, 0, 0, 0, 0, 0x80, 0], vec![0x80, 0, 0, 0, 0, 0, 0x80, 0]], palette: vec![[0, 0, 0]; 4] };
        assert_eq!(picture.row_bytes(), 4);
        assert_eq!((picture.pixel(0, 0), picture.pixel(16, 1), picture.pixel(1, 0), picture.pixel(17, 0)), (Some(2), Some(3), Some(0), None));
        assert_eq!(picture.count_not(0), 2);
        assert_eq!(picture.header().planes, 2);
        assert_eq!(picture.colour_map().len(), 12);
        assert_eq!(unpack(&picture.body()), [0, 0, 0, 0, 0x80, 0, 0, 0, 0, 0, 0x80, 0, 0, 0, 0x80, 0]);
    }
}
