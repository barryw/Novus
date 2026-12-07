//@ fail: borrow of moved value: `lock`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let lock = dos.Lock(c"RAM:x", Access::Read).unwrap();
    let file = dos.OpenFromLock(lock);
    let _ = dos.DupLock(&lock);
}
fn main() {}
