//@ fail: cannot move out of `font` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics) {
    let font = gfx.OpenFont(c"topaz.font", 8, 0, 0).unwrap();
    let ruler = gfx.InitRastPort(None).unwrap();
    gfx.SetFont(&ruler, &font);
    gfx.CloseFont(font);
    gfx.TextLength(&ruler, b"with a closed font");
}
fn main() {}
