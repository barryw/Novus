//@ fail: borrow of moved value: `iff`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(iffparse: &Iffparse) {
    let mut iff = iffparse.AllocIFF().unwrap();
    iffparse.FreeIFF(iff);
    iffparse.CloseIFF(&mut iff);
}
fn main() {}
