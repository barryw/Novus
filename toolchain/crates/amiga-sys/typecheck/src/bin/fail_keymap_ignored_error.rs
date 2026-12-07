//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn check(keymap: &Keymap) {
    let mut pairs = [0u8; 6];
    let count: usize = keymap.MapANSI(b"a", &mut pairs, None);
}
fn main() {}
