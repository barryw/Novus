//@ fail: `gfx` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check() {
    let cm;
    {
        let gfx = Graphics::open(37).unwrap();
        cm = gfx.GetColorMap(4);
    }
    drop(cm);
}
fn main() {}
