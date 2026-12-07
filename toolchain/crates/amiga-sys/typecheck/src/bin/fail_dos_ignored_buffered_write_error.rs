//@ fail: unused `Result` that must be used
#![allow(unused)]
#![deny(unused_must_use)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let output = dos.Output().unwrap();
    dos.FPuts(&output, c"x");
}
fn main() {}
