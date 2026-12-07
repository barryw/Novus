//@ fail: borrow of moved value: `program`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    // SAFETY: compile-only.
    let program = unsafe { dos.LoadSeg(c"C:Dir") }.unwrap();
    dos.UnLoadSeg(program);
    let _ = program.as_raw();
}
fn main() {}
