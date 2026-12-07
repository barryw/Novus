//@ fail: no method named `OpenWindowTagList` found
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let _ = unsafe { dos.OpenWindowTagList(None, None) };
}
fn main() {}
