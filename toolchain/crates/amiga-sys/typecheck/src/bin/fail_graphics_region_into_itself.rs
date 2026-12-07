//@ fail: cannot borrow `region` as mutable because it is also borrowed as immutable
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics) {
    let mut region = gfx.NewRegion().unwrap();
    gfx.OrRegionRegion(&region, &mut region);
}
fn main() {}
