//@ fail: borrow of moved value: `command`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(rexx: &Rexxsyslib) {
    let command = rexx.CreateArgstring(b"x").unwrap();
    rexx.DeleteArgstring(command);
    let _ = rexx.LengthArgstring(&command);
}
fn main() {}
