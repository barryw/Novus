//@ fail: cannot move out of `lock` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, ExAllControl, ExAllType, NotifyBy, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let lock = dos.Lock(c"RAM:", Access::Read).unwrap();
    let mut control = ExAllControl::new(dos, &lock, 4096, ExAllType::Name, None).unwrap();
    let _ = dos.ExAll(&mut control);
    dos.UnLock(lock);
    let _ = dos.ExAll(&mut control);
}
fn main() {}
