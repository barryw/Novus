//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn info(layers: &Layers) {
    let Some(info) = layers.NewLayerInfo() else { return };
    let raw: NonNull<t::Layer_Info> = info.as_raw();
    // SAFETY: compile-only.
    unsafe {
        layers.LockLayerInfo(raw);
        layers.UnlockLayerInfo(raw);
    }
    layers.DisposeLayerInfo(info);
    let kept: NonNull<t::Layer_Info> = layers.NewLayerInfo().unwrap().into_raw();
    // SAFETY: compile-only.
    drop(unsafe { amiga_sys::layers::LayerInfo::from_raw(layers, kept) });
}

fn main() {
    let _ = info as fn(_);
}
