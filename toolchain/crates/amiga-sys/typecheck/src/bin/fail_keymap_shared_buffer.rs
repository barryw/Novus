//@ fail: types differ in mutability
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn check(keymap: &Keymap, event: &t::InputEvent) {
    let typed = [0u8; 16];
    let _ = keymap.MapRawKey(event, &typed, None);
}
fn main() {}
