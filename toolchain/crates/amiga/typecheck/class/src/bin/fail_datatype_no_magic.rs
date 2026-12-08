//@ fail: datatype needs a recognizer: magic = b"..."
#![no_std]
#![no_main]
use amiga::datatype::prelude::*;

#[amiga_datatype(name = "typecheck.datatype", version = 1, revision = 0)]
pub fn decode(_file: &mut File<'_>, _picture: &mut Picture<'_>) -> Result<(), Error> {
    Err(Error::Invalid)
}
