//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn check(utility: &Utility) {
    let (quotient, remainder): (i32, i32) = utility.SDivMod32(1, 0);
}
fn main() {}
