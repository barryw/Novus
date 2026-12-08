//@ fail: cannot be shared between threads safely
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, ExAllControl, ExAllType, NotifyBy, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn send<T: Send>(_: T) {}

fn check(dos: &'static Dos) {
    send(dos.LockDosList(t::LDF_VOLUMES | t::LDF_READ).unwrap());
}
fn main() {}
