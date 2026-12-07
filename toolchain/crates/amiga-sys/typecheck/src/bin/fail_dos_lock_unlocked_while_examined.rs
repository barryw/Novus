//@ fail: cannot move out of `lock` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let lock = dos.Lock(c"RAM:", Access::Read).unwrap();
    let mut info = dos.Examine(&lock).unwrap();
    dos.UnLock(lock);
    let other = dos.Lock(c"RAM:", Access::Read).unwrap();
    let _ = dos.ExNext(&other, &mut info);
}
fn main() {}
