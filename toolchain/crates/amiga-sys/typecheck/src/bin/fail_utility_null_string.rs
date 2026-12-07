//@ fail: expected `&CStr`, found `Option<_>`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn check(utility: &Utility) {
    let _ = utility.Stricmp(None, c"a");
}
fn main() {}
