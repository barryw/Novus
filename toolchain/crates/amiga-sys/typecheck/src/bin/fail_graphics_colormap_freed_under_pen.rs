//@ fail: cannot move out of `cm` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics) {
    let v39 = gfx.v39().unwrap();
    let cm = gfx.GetColorMap(32).unwrap();
    let pen = v39.ObtainBestPenA(&cm, 0, 0, 0, Precision::Image, false);
    gfx.FreeColorMap(cm);
    drop(pen);
}
fn main() {}
