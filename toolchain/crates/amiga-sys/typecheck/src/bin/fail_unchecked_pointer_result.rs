//@ fail: no field `RPort` on type `Option<NonNull<amiga_sys::types::Window>>`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(intuition: &Intuition) {
    let window = unsafe { intuition.OpenWindowTagList(None, None) };
    let _ = window.RPort;
}
fn main() {}
