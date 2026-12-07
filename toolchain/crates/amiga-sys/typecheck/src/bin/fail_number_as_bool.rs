//@ fail: expected `bool`, found integer
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(intuition: &Intuition, window: NonNull<t::Window>) {
    unsafe { intuition.WindowLimits(window, 1, 1, 1, 1) == 1 };
}
fn main() {}
