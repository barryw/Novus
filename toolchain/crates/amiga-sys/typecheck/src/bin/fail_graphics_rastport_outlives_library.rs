//@ fail: `gfx` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check() {
    let gfx = Graphics::open(37).unwrap();
    let bitmap = gfx.InitBitMap(1, 64, 64).unwrap();
    let rp;
    {
        let gfx = Graphics::open(37).unwrap();
        rp = gfx.InitRastPort(&bitmap);
    }
    drop(rp);
}
fn main() {}
