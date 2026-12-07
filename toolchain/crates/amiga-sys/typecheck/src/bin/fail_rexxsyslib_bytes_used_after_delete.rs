//@ fail: cannot move out of `command` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(rexx: &Rexxsyslib) {
    let command = rexx.CreateArgstring(b"x").unwrap();
    let bytes = command.as_bytes();
    rexx.DeleteArgstring(command);
    let _ = bytes.len();
}
fn main() {}
