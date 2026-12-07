//@ fail: borrow of moved value: `bitmap`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics) {
    let v39 = gfx.v39().unwrap();
    let bitmap = v39.AllocBitMap(64, 64, 1, 0, None).unwrap();
    v39.FreeBitMap(bitmap);
    let _ = gfx.BltBitMap(&bitmap, 0, 0, &bitmap, 8, 8, 8, 8, 0xC0, 0xFF);
}
fn main() {}
