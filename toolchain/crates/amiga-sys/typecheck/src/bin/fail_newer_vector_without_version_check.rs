//@ fail: no method named `ScrollWindowRaster` found for reference `&Intuition`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(intuition: &Intuition, window: NonNull<t::Window>) {
    unsafe { intuition.ScrollWindowRaster(window, 0, 1, 0, 0, 10, 10) };
}
fn main() {}
