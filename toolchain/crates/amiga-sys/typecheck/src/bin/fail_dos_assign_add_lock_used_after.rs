//@ fail: borrow of moved value: `lock`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, ExAllControl, ExAllType, NotifyBy, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let lock = dos.Lock(c"RAM:", Access::Read).unwrap();
    let _ = dos.AssignAdd(c"WORK", lock);
    let _ = dos.Info(&lock);
}
fn main() {}
