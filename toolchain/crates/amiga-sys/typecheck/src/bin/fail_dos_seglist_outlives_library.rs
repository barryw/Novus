//@ fail: `dos` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check() {
    let program;
    {
        let dos = Dos::open(37).unwrap();
        // SAFETY: compile-only.
        program = unsafe { dos.LoadSeg(c"C:Dir") };
    }
    drop(program);
}
fn main() {}
