//@ fail: cannot borrow `anchor` as mutable because it is also borrowed as immutable
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, ExAllControl, ExAllType, NotifyBy, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let mut anchor = dos.MatchFirst(c"RAM:#?", 0, 0, 0).unwrap();
    let info = anchor.info();
    let _ = dos.MatchNext(&mut anchor);
    let _ = info.fib_Size;
}
fn main() {}
