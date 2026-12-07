//@ fail: expected an array with a size of 16, found one with a size of 8
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let mut date = [0u8; 8];
    let _ = dos.DateToStr(&dos.DateStamp(), DateFormat::Dos, false, None, Some(&mut date), None);
}
fn main() {}
