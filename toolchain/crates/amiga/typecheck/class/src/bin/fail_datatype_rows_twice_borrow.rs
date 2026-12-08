//@ fail: cannot borrow `*picture` as mutable because previous closure requires unique access
#![no_std]
#![no_main]
use amiga::datatype::prelude::*;

#[amiga_datatype(name = "typecheck.datatype", version = 1, revision = 0, magic = b"TC")]
pub fn decode(file: &mut File<'_>, picture: &mut Picture<'_>) -> Result<(), Error> {
    picture.rows(1, 1, Format::Rgb, |_, _| picture.rows(1, 1, Format::Rgb, |_, row| file.read_exact(row)))
}
