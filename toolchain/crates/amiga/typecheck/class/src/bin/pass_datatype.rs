//@ pass
#![no_std]
#![no_main]
#![forbid(unsafe_code)]
use amiga::datatype::prelude::*;

#[amiga_datatype(name = "typecheck.datatype", version = 1, revision = 2, magic = b"\x89TC\0", pattern = "#?.tc")]
pub fn decode(file: &mut File<'_>, picture: &mut Picture<'_>) -> Result<(), Error> {
    let mut header = [0u8; 6];
    file.read_exact(&mut header)?;
    let palette = [[0, 0, 0], [255, 255, 255]];
    let width = u32::from(header[4]);
    picture.rows(width, u32::from(header[5]), Format::Indexed(&palette), |y, row| {
        if y > 100 {
            return Err(Error::Unsupported);
        }
        let read = file.read(row)?;
        if read == row.len() { Ok(()) } else { Err(Error::Truncated) }
    })
}
