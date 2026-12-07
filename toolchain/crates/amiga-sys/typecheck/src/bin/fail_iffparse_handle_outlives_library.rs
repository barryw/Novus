//@ fail: `iffparse` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check() {
    let iff;
    {
        let iffparse = Iffparse::open(37).unwrap();
        iff = iffparse.AllocIFF();
    }
    drop(iff);
}
fn main() {}
