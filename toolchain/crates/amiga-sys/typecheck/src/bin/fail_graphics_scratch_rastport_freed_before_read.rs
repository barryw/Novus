//@ fail: cannot move out of `scratch` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics, rp: &RastPort<'_>) {
    let scratch = gfx.InitBitMap(2, 16, 1).unwrap();
    let temprp = gfx.InitRastPort(&scratch).unwrap();
    drop(scratch);
    gfx.ReadPixelArray8(rp, 0, 0, 9, 0, &mut [0; 16], &temprp);
}
fn main() {}
