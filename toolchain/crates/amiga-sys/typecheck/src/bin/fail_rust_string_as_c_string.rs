//@ fail: From<&str>` is not satisfied
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let _ = unsafe { dos.Open("S:Startup-Sequence", t::MODE_OLDFILE as i32) };
}
fn main() {}
