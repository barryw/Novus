//@ fail: expected `BPTR`, found integer
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let _ = unsafe { dos.Close(5) };
}
fn main() {}
