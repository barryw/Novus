//@ fail: unused return value of `Dos::Open` that must be used
#![allow(unused)]
#![deny(unused_must_use)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;
fn check(dos: &Dos) {
    unsafe { dos.Open(c"RAM:x", t::MODE_NEWFILE as i32) };
}
fn main() {}
