//@ fail: borrow of moved value: `info`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn check(layers: &Layers) {
    let info = layers.NewLayerInfo().unwrap();
    layers.DisposeLayerInfo(info);
    let _ = info.as_raw();
}
fn main() {}
