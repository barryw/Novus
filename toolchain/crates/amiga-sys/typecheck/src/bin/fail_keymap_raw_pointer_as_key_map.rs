//@ fail: From<NonNull<amiga_sys::types::KeyMap>>` is not satisfied
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn check(keymap: &Keymap, event: &t::InputEvent, raw: NonNull<t::KeyMap>) {
    let mut typed = [0u8; 16];
    let _ = keymap.MapRawKey(event, &mut typed, raw);
}
fn main() {}
