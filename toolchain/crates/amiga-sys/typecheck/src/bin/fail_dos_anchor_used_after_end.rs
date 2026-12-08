//@ fail: borrow of moved value: `anchor`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, ExAllControl, ExAllType, NotifyBy, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let anchor = dos.MatchFirst(c"RAM:#?", 64, 0, 0).unwrap();
    dos.MatchEnd(anchor);
    let _ = anchor.path();
}
fn main() {}
