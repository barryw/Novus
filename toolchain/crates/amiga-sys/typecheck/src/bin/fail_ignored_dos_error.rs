//@ fail: unused `Result` that must be used
#![allow(unused)]
#![deny(unused_must_use)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
fn check(dos: &Dos) {
    dos.DeleteFile(c"RAM:x");
}
fn main() {}
