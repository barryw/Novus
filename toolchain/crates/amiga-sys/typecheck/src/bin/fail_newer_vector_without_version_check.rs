//@ fail: no method named `SetWindowPointerA` found for reference `&Intuition`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(intuition: &Intuition, window: NonNull<t::Window>) {
    unsafe { intuition.SetWindowPointerA(window, None) };
}
fn main() {}
