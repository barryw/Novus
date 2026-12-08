//@ fail: a datatype decoder is a safe fn(&mut File, &mut Picture) -> Result<(), Error>
#![no_std]
#![no_main]
use amiga::datatype::prelude::*;

#[amiga_datatype(name = "typecheck.datatype", version = 1, revision = 0, magic = b"TC")]
pub fn decode(_file: &mut File<'_>) -> Result<(), Error> {
    Err(Error::Invalid)
}
