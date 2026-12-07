//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(iffparse: &Iffparse, mut iff: amiga_sys::iffparse::Handle<'_>) {
    let _ = iffparse.OpenIFF(&mut iff, t::IFFF_WRITE);
}
fn main() {}
