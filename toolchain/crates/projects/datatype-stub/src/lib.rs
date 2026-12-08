//! Picture datatype for a tiny format: `RUSTDT`, width and height as
//! big-endian 16-bit numbers, then three bytes (red, green, blue) per pixel,
//! row by row from the top.
#![no_std]
#![forbid(unsafe_code)]

use amiga::datatype::prelude::*;

/// Opens files that start with `RUSTDT`.
#[amiga_datatype(name = "datatype-stub.datatype", version = 1, revision = 0, magic = b"RUSTDT")]
pub fn decode(file: &mut File<'_>, picture: &mut Picture<'_>) -> Result<(), Error> {
    let mut header = [0u8; 10];
    file.read_exact(&mut header)?;
    if &header[..6] != b"RUSTDT" {
        return Err(Error::Invalid);
    }
    let width = u16::from_be_bytes([header[6], header[7]]);
    let height = u16::from_be_bytes([header[8], header[9]]);
    picture.rows(width.into(), height.into(), Format::Rgb, |_, row| file.read_exact(row))
}
