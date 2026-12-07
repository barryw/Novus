//@ fail: expected `i32`, found `BPTR`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let _: i32 = unsafe { dos.ParentDir(t::BPTR::NULL) };
}
fn main() {}
