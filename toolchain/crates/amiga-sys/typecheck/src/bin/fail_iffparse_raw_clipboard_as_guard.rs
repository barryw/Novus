//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, ClipboardHandle, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(iffparse: &Iffparse, raw: NonNull<t::ClipboardHandle>) {
    let mut iff = iffparse.AllocIFF().unwrap();
    let _ = iffparse.InitIFFasClip(&mut iff, raw);
}
fn main() {}
