//@ fail: borrow of moved value: `args`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let mut array = [0i32; 1];
    let args = dos.ReadArgs(c"NAME", &mut array).unwrap();
    dos.FreeArgs(args);
    let _ = args.as_raw();
}
fn main() {}
