//@ fail: cannot be shared between threads safely
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, ClipboardHandle, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(iffparse: &'static Iffparse) {
    let clipboard = iffparse.OpenClipboard(0).unwrap();
    // CloseClipboard must run in the task that opened it.
    std::thread::spawn(move || drop(clipboard));
}
fn main() {}
