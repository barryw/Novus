//@ fail: unused return value of `Dos::LoadSeg` that must be used
#![allow(unused)]
#![deny(unused_must_use)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;
fn check(dos: &Dos) {
    unsafe { dos.LoadSeg(c"RAM:x") };
}
fn main() {}
