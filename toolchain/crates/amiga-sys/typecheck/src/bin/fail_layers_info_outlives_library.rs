//@ fail: `layers` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn check() {
    let info;
    {
        let layers = Layers::open(37).unwrap();
        info = layers.NewLayerInfo();
    }
    drop(info);
}
fn main() {}
