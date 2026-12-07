//@ fail: borrow of moved value: `object`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let object = dos.AllocDosObject(DosObjectType::StdPkt).unwrap();
    dos.FreeDosObject(object);
    let _ = object.as_raw();
}
fn main() {}
