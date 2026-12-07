//@ fail: borrow of moved value: `serial`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Misc;
use amiga_sys::misc::Unit;

fn check(misc: &Misc) {
    let serial = misc.AllocMiscResource(Unit::SerialPort, c"typecheck").unwrap();
    misc.FreeMiscResource(serial);
    let _ = serial.as_raw();
}
fn main() {}
