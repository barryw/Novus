//@ fail: no method named `UDivMod64` found
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn check(utility: &Utility) {
    let _ = utility.UDivMod64(0, 1, 1);
}
fn main() {}
