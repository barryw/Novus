//@ fail: types differ in mutability
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn check(timer: &Timer) {
    let now = t::timeval { tv_secs: 0, tv_micro: 0 };
    timer.GetSysTime(&now);
}
fn main() {}
