//@ fail: cannot move out of `gfx` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, gfx: Graphics) {
    let mut window = intuition.OpenWindowTagList(&[]).unwrap();
    window.set_font(gfx.OpenFont(c"topaz.font", 9, 0, 0).unwrap());
    drop(gfx);
    intuition.WindowToFront(&window);
}
fn main() {}
