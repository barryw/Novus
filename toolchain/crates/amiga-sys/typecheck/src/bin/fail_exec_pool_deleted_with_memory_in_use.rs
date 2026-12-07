//@ fail: cannot move out of `pool` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec) {
    let pool = exec.CreatePool(0, 4096, 1024).unwrap();
    let memory = exec.AllocPooled(&pool, 16).unwrap();
    exec.DeletePool(pool);
    let _ = memory.as_ptr();
}
fn main() {}
