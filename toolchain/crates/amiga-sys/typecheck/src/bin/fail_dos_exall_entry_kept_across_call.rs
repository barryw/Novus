//@ fail: cannot borrow `control` as mutable more than once at a time
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, ExAllControl, ExAllType, NotifyBy, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos, lock: &amiga_sys::dos::Lock) {
    let mut control = ExAllControl::new(dos, lock, 4096, ExAllType::Name, None).unwrap();
    let first = dos.ExAll(&mut control).unwrap().unwrap().next().unwrap();
    let _ = dos.ExAll(&mut control);
    let _ = first.name();
}
fn main() {}
