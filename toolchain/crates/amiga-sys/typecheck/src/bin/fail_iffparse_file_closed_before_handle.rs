//@ fail: cannot move out of `file` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(dos: &Dos, iffparse: &Iffparse) {
    let file = dos.Open(c"RAM:x", OpenMode::Old).unwrap();
    let mut iff = iffparse.AllocIFF().unwrap();
    let _ = iffparse.InitIFFasDOS(&mut iff, &file);
    let _ = dos.Close(file);
    let _ = iffparse.OpenIFF(&mut iff, Mode::Read);
}
fn main() {}
