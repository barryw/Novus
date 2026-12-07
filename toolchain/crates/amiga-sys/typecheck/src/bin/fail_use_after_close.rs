//@ fail: borrow of moved value: `dos`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(dos: Dos) {
    drop(dos);
    let _ = unsafe { dos.Output() };
}
fn main() {}
