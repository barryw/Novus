//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics, cm: &ColorMap) {
    let v39 = gfx.v39().unwrap();
    let _ = v39.ObtainBestPenA(cm, 0, 0, 0, t::PRECISION_GUI, false);
}
fn main() {}
