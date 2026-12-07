//@ fail: cannot move out of `font` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics) {
    let font = gfx.OpenFont(c"topaz.font", 8, 0, 0).unwrap();
    let bitmap = gfx.InitBitMap(1, 64, 64).unwrap();
    let rp = gfx.InitRastPort(&bitmap).unwrap();
    gfx.SetFont(&rp, &font);
    gfx.CloseFont(font);
    gfx.Text(&rp, b"with a closed font");
}
fn main() {}
