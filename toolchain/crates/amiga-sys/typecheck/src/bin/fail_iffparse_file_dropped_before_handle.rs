//@ fail: `file` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(dos: &Dos, iffparse: &Iffparse) {
    let mut iff = iffparse.AllocIFF().unwrap();
    // Declared after the handle, so dropped, and closed, before it.
    let file = dos.Open(c"RAM:x", OpenMode::Old).unwrap();
    let _ = iffparse.InitIFFasDOS(&mut iff, &file);
}
fn main() {}
