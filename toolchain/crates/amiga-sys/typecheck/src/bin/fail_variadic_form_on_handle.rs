//@ fail: no method named `OpenWindowTags` found
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(intuition: &Intuition) {
    let _ = unsafe { intuition.OpenWindowTags(None, &[0]) };
}
fn main() {}
