//@ fail: expected `&File<'_>`, found `BPTR`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos, handle: t::BPTR) {
    let _ = dos.Write(handle, b"x");
}
fn main() {}
