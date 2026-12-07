//@ fail: no method named `as_ptr` found for enum `Option
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(exec: &Exec) {
    let _ = exec.AllocVec(16, 0).as_ptr();
}
fn main() {}
