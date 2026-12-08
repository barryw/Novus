//@ fail: `list` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, ExAllControl, ExAllType, NotifyBy, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let entries = {
        let list = dos.LockDosList(t::LDF_ASSIGNS | t::LDF_READ).unwrap();
        list.entries(t::LDF_ASSIGNS)
    };
    let _ = entries.count();
}
fn main() {}
