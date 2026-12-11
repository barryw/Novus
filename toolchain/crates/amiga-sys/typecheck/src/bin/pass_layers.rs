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
    // SAFETY: compile-only; the next line takes it back.
    let kept: NonNull<t::Layer_Info> = unsafe { layers.NewLayerInfo().unwrap().into_raw() };
    // SAFETY: compile-only.
    drop(unsafe { amiga_sys::layers::LayerInfo::from_raw(layers, kept) });
}

fn main() {
    let _ = info as fn(_);
}
