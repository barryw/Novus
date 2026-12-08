//! QOI picture datatype: decodes QOI images row by row into picture.datatype.
#![no_std]
#![forbid(unsafe_code)]

use amiga::datatype::prelude::*;
use amiga_core::qoi::{Decoder, Error as QoiError};

/// Opens files that start with `qoif`.
#[amiga_datatype(name = "qoi.datatype", version = 1, revision = 0, magic = b"qoif")]
pub fn decode(file: &mut File<'_>, picture: &mut Picture<'_>) -> Result<(), Error> {
    let mut decoder = Decoder::new(file).map_err(qoi_error)?;
    let header = decoder.header();
    let format = if header.channels == 4 { Format::Rgba } else { Format::Rgb };
    picture.rows(header.width, header.height, format, |_, row| {
        let size = if header.channels == 4 { 4 } else { 3 };
        for pixel in row.chunks_exact_mut(size) {
            let rgba = decoder.next_pixel().map_err(qoi_error)?.ok_or(Error::Truncated)?;
            pixel.copy_from_slice(&rgba[..size]);
        }
        Ok(())
    })?;
    // The end marker follows the last pixel.
    decoder.next_pixel().map_err(qoi_error)?;
    Ok(())
}

fn qoi_error(error: QoiError) -> Error {
    if error == QoiError::Truncated { Error::Truncated } else { Error::Invalid }
}
