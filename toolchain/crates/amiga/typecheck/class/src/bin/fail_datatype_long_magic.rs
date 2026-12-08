//@ fail: magic must be 1 to 64 bytes
#![no_std]
#![no_main]
use amiga::datatype::prelude::*;

#[amiga_datatype(name = "typecheck.datatype", version = 1, revision = 0, magic = b"0123456789012345678901234567890123456789012345678901234567890123x")]
pub fn decode(_file: &mut File<'_>, _picture: &mut Picture<'_>) -> Result<(), Error> {
    Err(Error::Invalid)
}
