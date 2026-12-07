//@ fail: `keymap` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn check() {
    let map;
    {
        let keymap = Keymap::open(37).unwrap();
        map = keymap.AskKeyMapDefault();
    }
    drop(map);
}
fn main() {}
