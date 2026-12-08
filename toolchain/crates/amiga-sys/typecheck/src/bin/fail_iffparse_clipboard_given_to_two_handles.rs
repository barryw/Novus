//@ fail: use of moved value: `clipboard`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, ClipboardHandle, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(iffparse: &Iffparse) {
    let clipboard = iffparse.OpenClipboard(0).unwrap();
    let mut first = iffparse.AllocIFF().unwrap();
    let mut second = iffparse.AllocIFF().unwrap();
    let _ = iffparse.InitIFFasClip(&mut first, clipboard);
    let _ = iffparse.InitIFFasClip(&mut second, clipboard);
}
fn main() {}
