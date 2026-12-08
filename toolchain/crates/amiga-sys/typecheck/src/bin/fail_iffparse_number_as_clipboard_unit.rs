//@ fail: literal out of range for `u8`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, ClipboardHandle, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(iffparse: &Iffparse) {
    let _ = iffparse.OpenClipboard(256);
}
fn main() {}
