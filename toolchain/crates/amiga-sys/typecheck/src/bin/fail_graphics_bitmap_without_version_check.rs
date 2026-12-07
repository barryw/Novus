//@ fail: no method named `AllocBitMap` found
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics) {
    let _ = gfx.AllocBitMap(64, 64, 1, 0, None);
}
fn main() {}
