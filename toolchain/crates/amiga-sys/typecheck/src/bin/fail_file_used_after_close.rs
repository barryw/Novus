//@ fail: borrow of moved value: `file`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let file = dos.Open(c"RAM:x", OpenMode::New).unwrap();
    let _ = dos.Close(file);
    let _ = dos.Write(&file, b"late");
}
fn main() {}
