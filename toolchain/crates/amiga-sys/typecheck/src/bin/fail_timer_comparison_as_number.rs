//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn check(timer: &Timer, a: &t::timeval, b: &t::timeval) {
    let _: i32 = timer.CmpTime(a, b);
}
fn main() {}
