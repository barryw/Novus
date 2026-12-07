//@ fail: expected `OpenMode`, found `Access`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let _ = dos.Open(c"RAM:x", Access::Read);
}
fn main() {}
