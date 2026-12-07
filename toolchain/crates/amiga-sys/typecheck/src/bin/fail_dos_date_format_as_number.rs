//@ fail: expected `DateFormat`, found
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let _ = dos.DateToStr(&dos.DateStamp(), t::FORMAT_DOS, false, None, None, None);
}
fn main() {}
