//@ fail: `gfx` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check() {
    let bitmap;
    {
        let gfx = Graphics::open(39).unwrap();
        bitmap = gfx.v39().unwrap().AllocBitMap(64, 64, 2, 0, None);
    }
    drop(bitmap);
}
fn main() {}
