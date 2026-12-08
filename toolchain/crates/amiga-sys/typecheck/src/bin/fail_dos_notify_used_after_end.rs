//@ fail: borrow of moved value: `notify`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, ExAllControl, ExAllType, NotifyBy, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let notify = dos.StartNotify(c"RAM:", NotifyBy::Message, 0, 0).unwrap();
    dos.EndNotify(notify);
    let _ = notify.take_message();
}
fn main() {}
