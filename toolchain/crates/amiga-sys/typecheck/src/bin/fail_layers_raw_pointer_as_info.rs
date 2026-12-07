//@ fail: expected `LayerInfo<'_>`, found `NonNull<Layer_Info>`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn check(layers: &Layers, raw: NonNull<t::Layer_Info>) {
    layers.DisposeLayerInfo(raw);
}
fn main() {}
