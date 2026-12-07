//@ fail: borrow of moved value: `pen`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics, cm: &ColorMap) {
    let v39 = gfx.v39().unwrap();
    let pen = v39.ObtainPen(cm, None, 0, 0, 0, 0).unwrap();
    v39.ReleasePen(pen);
    let _ = pen.number();
}
fn main() {}
