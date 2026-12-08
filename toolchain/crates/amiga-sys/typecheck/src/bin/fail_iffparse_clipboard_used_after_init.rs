//@ fail: borrow of moved value: `clipboard`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, ClipboardHandle, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(iffparse: &Iffparse) {
    let clipboard = iffparse.OpenClipboard(0).unwrap();
    let mut iff = iffparse.AllocIFF().unwrap();
    let _ = iffparse.InitIFFasClip(&mut iff, clipboard);
    // The handle owns it now: it cannot be closed, or given to a second handle.
    let _ = clipboard.as_raw();
}
fn main() {}
