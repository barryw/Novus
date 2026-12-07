//@ fail: types differ in mutability
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let file = dos.Open(c"RAM:x", OpenMode::Old).unwrap();
    let buffer = [0u8; 4];
    let _ = dos.Read(&file, &buffer);
}
fn main() {}
