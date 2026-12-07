//@ fail: cannot borrow `iff` as mutable because it is also borrowed as immutable
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(iffparse: &Iffparse, mut iff: amiga_sys::iffparse::Handle<'_>) {
    let header = iffparse.FindProp(&iff, 1, 2);
    let _ = iffparse.ParseIFF(&mut iff, Control::Scan);
    let _ = header.map(<[u8]>::len);
}
fn main() {}
