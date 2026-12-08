//@ fail: cannot return value referencing local variable `dos`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, ExAllControl, ExAllType, NotifyBy, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn watch() -> amiga_sys::dos::Notify<'static> {
    let dos = Dos::open(37).unwrap();
    dos.StartNotify(c"RAM:", NotifyBy::Signal, 0, 0).unwrap()
}
fn main() {}
