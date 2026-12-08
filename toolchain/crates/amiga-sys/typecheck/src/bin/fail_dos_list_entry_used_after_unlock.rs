//@ fail: cannot move out of `list` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, ExAllControl, ExAllType, NotifyBy, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let list = dos.LockDosList(t::LDF_VOLUMES | t::LDF_READ).unwrap();
    let entry = dos.NextDosEntry(&list, None, t::LDF_VOLUMES).unwrap();
    dos.UnLockDosList(list);
    let _ = entry.name(&mut [0u8; 32]);
}
fn main() {}
