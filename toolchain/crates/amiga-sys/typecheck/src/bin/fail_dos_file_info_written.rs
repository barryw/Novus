//@ fail: cannot assign to data in dereference of `FileInfo
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let lock = dos.Lock(c"RAM:", Access::Read).unwrap();
    let mut info = dos.Examine(&lock).unwrap();
    info.fib_DiskKey = 0;
    let _ = dos.ExNext(&lock, &mut info);
}
fn main() {}
