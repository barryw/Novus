//@ fail: expected `Unit`, found integer
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Misc;

fn check(misc: &Misc) {
    let _ = misc.AllocMiscResource(4, c"typecheck");
}
fn main() {}
