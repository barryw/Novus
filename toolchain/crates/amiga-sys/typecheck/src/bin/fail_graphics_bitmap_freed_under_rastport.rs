//@ fail: cannot move out of `bitmap` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics) {
    let v39 = gfx.v39().unwrap();
    let bitmap = v39.AllocBitMap(64, 64, 1, 0, None).unwrap();
    let rp = gfx.InitRastPort(&bitmap).unwrap();
    v39.FreeBitMap(bitmap);
    gfx.WritePixel(&rp, 0, 0);
}
fn main() {}
