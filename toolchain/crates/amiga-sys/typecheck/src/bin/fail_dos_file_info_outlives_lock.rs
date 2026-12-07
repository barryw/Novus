//@ fail: `lock` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let info;
    {
        let lock = dos.Lock(c"RAM:", Access::Read).unwrap();
        info = dos.Examine(&lock);
    }
    drop(info);
}
fn main() {}
