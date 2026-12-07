//@ fail: borrow of moved value: `memory`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec) {
    let memory = exec.AllocMem(16, 0).unwrap();
    exec.FreeMem(memory);
    let _ = memory.as_ptr();
}
fn main() {}
