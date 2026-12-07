//@ fail: borrow of moved value: `raster`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics) {
    let raster = gfx.AllocRaster(320, 200).unwrap();
    gfx.FreeRaster(raster);
    let _ = raster.as_ptr();
}
fn main() {}
