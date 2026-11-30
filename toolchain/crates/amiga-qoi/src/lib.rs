//! Streaming decoder for QOI images, with no allocator or AmigaOS dependency.
#![no_std]
#![deny(missing_docs)]

/// Source that can supply exactly the requested bytes.
pub trait Source {
    /// Returns `false` when bytes are unavailable or an I/O error occurs.
    fn read_exact(&mut self, output: &mut [u8]) -> bool;
}

impl Source for &[u8] {
    fn read_exact(&mut self, output: &mut [u8]) -> bool {
        if self.len() < output.len() {
            return false;
        }
        let (head, tail) = self.split_at(output.len());
        output.copy_from_slice(head);
        *self = tail;
        true
    }
}

/// QOI image header. Channels describes source intent; decoded pixels are RGBA.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Header {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Source channels, 3 for RGB or 4 for RGBA.
    pub channels: u8,
    /// Color space, 0 for sRGB or 1 for linear.
    pub colorspace: u8,
}

/// Decode failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// Header has wrong magic, dimensions, channels, or color space.
    InvalidHeader,
    /// Pixel count does not fit in 32 bits.
    TooLarge,
    /// Source ended before required bytes arrived.
    Truncated,
    /// Run exceeds image or end marker is invalid.
    InvalidData,
}

/// RGBA pixel with straight alpha.
pub type Pixel = [u8; 4];

/// Streaming QOI decoder. Holds only 64 indexed pixels plus source state.
pub struct Decoder<S: Source> {
    source: S,
    header: Header,
    index: [Pixel; 64],
    previous: Pixel,
    left: u32,
    run: u8,
    finished: bool,
}

impl<S: Source> Decoder<S> {
    /// Reads and validates the 14-byte QOI header.
    pub fn new(mut source: S) -> Result<Self, Error> {
        let mut bytes = [0u8; 14];
        if !source.read_exact(&mut bytes) {
            return Err(Error::Truncated);
        }
        let header = Header {
            width: u32::from_be_bytes(bytes[4..8].try_into().unwrap()),
            height: u32::from_be_bytes(bytes[8..12].try_into().unwrap()),
            channels: bytes[12],
            colorspace: bytes[13],
        };
        if &bytes[..4] != b"qoif"
            || header.width == 0
            || header.height == 0
            || !(3..=4).contains(&header.channels)
            || header.colorspace > 1
        {
            return Err(Error::InvalidHeader);
        }
        let left = header
            .width
            .checked_mul(header.height)
            .ok_or(Error::TooLarge)?;
        Ok(Self {
            source,
            header,
            index: [[0; 4]; 64],
            previous: [0, 0, 0, 255],
            left,
            run: 0,
            finished: false,
        })
    }

    /// Returns validated dimensions and source metadata.
    pub const fn header(&self) -> Header {
        self.header
    }

    /// Decodes one pixel. After final pixel, verifies eight-byte QOI end marker.
    pub fn next_pixel(&mut self) -> Result<Option<Pixel>, Error> {
        if self.left == 0 {
            if !self.finished {
                let mut marker = [0u8; 8];
                if !self.source.read_exact(&mut marker) {
                    return Err(Error::Truncated);
                }
                if marker != [0, 0, 0, 0, 0, 0, 0, 1] {
                    return Err(Error::InvalidData);
                }
                self.finished = true;
            }
            return Ok(None);
        }
        if self.run > 0 {
            self.run -= 1;
        } else {
            let byte = self.byte()?;
            match byte {
                0xfe => {
                    let mut rgb = [0; 3];
                    if !self.source.read_exact(&mut rgb) {
                        return Err(Error::Truncated);
                    }
                    self.previous[..3].copy_from_slice(&rgb);
                }
                0xff => {
                    if !self.source.read_exact(&mut self.previous) {
                        return Err(Error::Truncated);
                    }
                }
                byte if byte & 0xc0 == 0 => self.previous = self.index[byte as usize],
                byte if byte & 0xc0 == 0x40 => {
                    self.previous[0] =
                        self.previous[0].wrapping_add(((byte >> 4) & 3).wrapping_sub(2));
                    self.previous[1] =
                        self.previous[1].wrapping_add(((byte >> 2) & 3).wrapping_sub(2));
                    self.previous[2] = self.previous[2].wrapping_add((byte & 3).wrapping_sub(2));
                }
                byte if byte & 0xc0 == 0x80 => {
                    let second = self.byte()?;
                    let green = (byte & 0x3f).wrapping_sub(32);
                    self.previous[0] = self.previous[0]
                        .wrapping_add(green.wrapping_add((second >> 4).wrapping_sub(8)));
                    self.previous[1] = self.previous[1].wrapping_add(green);
                    self.previous[2] = self.previous[2]
                        .wrapping_add(green.wrapping_add((second & 15).wrapping_sub(8)));
                }
                byte => {
                    let count = (byte & 0x3f) as u32 + 1;
                    if count > self.left {
                        return Err(Error::InvalidData);
                    }
                    self.run = (count - 1) as u8;
                }
            }
            let pixel = self.previous;
            let hash = (pixel[0] as usize * 3
                + pixel[1] as usize * 5
                + pixel[2] as usize * 7
                + pixel[3] as usize * 11)
                & 63;
            self.index[hash] = pixel;
        }
        self.left -= 1;
        Ok(Some(self.previous))
    }

    fn byte(&mut self) -> Result<u8, Error> {
        let mut one = [0];
        if !self.source.read_exact(&mut one) {
            return Err(Error::Truncated);
        }
        Ok(one[0])
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    const END: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 1];

    fn image(width: u32, height: u32, chunks: &[u8]) -> std::vec::Vec<u8> {
        let mut out = std::vec::Vec::from(b"qoif".as_slice());
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&[4, 0]);
        out.extend_from_slice(chunks);
        out.extend_from_slice(&END);
        out
    }

    #[test]
    fn decodes_all_chunk_types() {
        // RGBA red, index red, diff (+1,0,-1), luma (+2,+1,0), run twice.
        let bytes = image(6, 1, &[0xff, 10, 20, 30, 255, 0x09, 0x79, 0xa1, 0x97, 0xc1]);
        let mut decoder = Decoder::new(bytes.as_slice()).unwrap();
        let mut pixels = std::vec::Vec::new();
        while let Some(pixel) = decoder.next_pixel().unwrap() {
            pixels.push(pixel);
        }
        assert_eq!(pixels.len(), 6);
        assert_eq!(pixels[0], [10, 20, 30, 255]);
        assert_eq!(pixels[1], pixels[0]);
        assert_eq!(pixels[2], [11, 20, 29, 255]);
        assert_eq!(pixels[3], [13, 21, 29, 255]);
        assert_eq!(pixels[4], pixels[3]);
        assert_eq!(pixels[5], pixels[3]);
    }

    #[test]
    fn rejects_bad_headers_runs_and_end_markers() {
        assert_eq!(Decoder::new(&b"bad"[..]).err(), Some(Error::Truncated));
        assert_eq!(
            Decoder::new(image(0, 1, &[]).as_slice()).err(),
            Some(Error::InvalidHeader)
        );
        let bytes = image(1, 1, &[0xc1]);
        assert_eq!(
            Decoder::new(bytes.as_slice()).unwrap().next_pixel(),
            Err(Error::InvalidData)
        );
        let mut bytes = image(1, 1, &[0xfe, 1, 2, 3]);
        *bytes.last_mut().unwrap() = 2;
        let mut decoder = Decoder::new(bytes.as_slice()).unwrap();
        assert_eq!(decoder.next_pixel(), Ok(Some([1, 2, 3, 255])));
        assert_eq!(decoder.next_pixel(), Err(Error::InvalidData));
    }
}
