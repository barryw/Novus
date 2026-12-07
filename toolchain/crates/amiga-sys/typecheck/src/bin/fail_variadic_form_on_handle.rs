//@ fail: no method named `NewObject` found
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(intuition: &Intuition) {
    let _ = unsafe { intuition.NewObject(None, c"buttongclass", &[0]) };
}
fn main() {}
