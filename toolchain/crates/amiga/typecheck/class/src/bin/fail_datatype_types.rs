//@ fail: mismatched types
#![no_std]
#![no_main]
use amiga::datatype::prelude::*;

#[amiga_datatype(name = "typecheck.datatype", version = 1, revision = 0, magic = b"TC")]
pub fn decode(_file: &mut File<'_>, _picture: &mut Picture<'_>) -> Result<(), u32> {
    Err(0)
}
