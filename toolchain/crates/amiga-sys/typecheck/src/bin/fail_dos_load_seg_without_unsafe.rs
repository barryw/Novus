//@ fail: call to unsafe function `amiga_sys::Dos::LoadSeg` is unsafe
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let _ = dos.LoadSeg(c"C:Dir");
}
fn main() {}
