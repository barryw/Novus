//@ fail: is unsafe and requires unsafe block
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let _ = dos.ParentDir(t::BPTR::NULL);
}
fn main() {}
