//@ fail: the trait bound `Rectangle: DisplayData` is not satisfied
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics) {
    let _ = gfx.GetDisplayInfoData::<t::Rectangle>(0);
}
fn main() {}
