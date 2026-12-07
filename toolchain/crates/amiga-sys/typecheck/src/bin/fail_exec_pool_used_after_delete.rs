//@ fail: borrow of moved value: `pool`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec) {
    let pool = exec.CreatePool(0, 4096, 1024).unwrap();
    exec.DeletePool(pool);
    let _ = exec.AllocPooled(&pool, 16);
}
fn main() {}
