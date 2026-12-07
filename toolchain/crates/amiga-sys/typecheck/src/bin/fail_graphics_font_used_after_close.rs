//@ fail: borrow of moved value: `font`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics) {
    let font = gfx.OpenFont(c"topaz.font", 8, 0, 0).unwrap();
    gfx.CloseFont(font);
    let _ = gfx.FontExtent(&font);
}
fn main() {}
