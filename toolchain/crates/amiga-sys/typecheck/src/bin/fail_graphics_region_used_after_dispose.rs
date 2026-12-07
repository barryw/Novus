//@ fail: borrow of moved value: `region`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics) {
    let mut region = gfx.NewRegion().unwrap();
    gfx.DisposeRegion(region);
    gfx.ClearRegion(&mut region);
}
fn main() {}
