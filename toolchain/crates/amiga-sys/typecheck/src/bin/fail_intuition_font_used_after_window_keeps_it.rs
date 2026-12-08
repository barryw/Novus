//@ fail: borrow of moved value: `font`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, gfx: &Graphics) {
    let mut window = intuition.OpenWindowTagList(&[]).unwrap();
    let font = gfx.OpenFont(c"topaz.font", 9, 0, 0).unwrap();
    window.set_font(font);
    gfx.FontExtent(&font);
}
fn main() {}
