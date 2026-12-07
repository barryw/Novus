//@ fail: expected `&File<'_>`, found `&Lock<'_>`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let lock = dos.Lock(c"RAM:x", Access::Read).unwrap();
    let _ = dos.SetFileSize(&lock, 0, SeekFrom::Beginning);
}
fn main() {}
