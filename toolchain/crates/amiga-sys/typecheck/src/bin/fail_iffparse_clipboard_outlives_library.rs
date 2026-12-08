//@ fail: `iffparse` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, ClipboardHandle, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check() {
    let clipboard;
    {
        let iffparse = Iffparse::open(39).unwrap();
        clipboard = iffparse.OpenClipboard(0);
    }
    drop(clipboard);
}
fn main() {}
