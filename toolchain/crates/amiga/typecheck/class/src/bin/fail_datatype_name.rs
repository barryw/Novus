//@ fail: name must be an ASCII .datatype filename without spaces or paths
#![no_std]
#![no_main]
use amiga::datatype::prelude::*;

#[amiga_datatype(name = "typecheck.class", version = 1, revision = 0, magic = b"TC")]
pub fn decode(_file: &mut File<'_>, _picture: &mut Picture<'_>) -> Result<(), Error> {
    Err(Error::Invalid)
}
