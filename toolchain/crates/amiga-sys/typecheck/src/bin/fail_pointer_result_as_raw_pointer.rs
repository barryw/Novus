//@ fail: expected `*mut Window`, found `Option<NonNull<Window>>`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(intuition: &Intuition) {
    let _: *mut t::Window = unsafe { intuition.OpenWindowTagList(None, None) };
}
fn main() {}
