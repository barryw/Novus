//@ fail: borrow of moved value: `memory`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(exec: &Exec) {
    let memory = exec.AllocVec(16, 0).unwrap();
    exec.FreeVec(memory);
    let _ = memory.as_ptr();
}
fn main() {}
