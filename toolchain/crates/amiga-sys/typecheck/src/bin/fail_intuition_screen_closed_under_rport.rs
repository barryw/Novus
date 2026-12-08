//@ fail: cannot move out of `screen` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, gfx: &Graphics) {
    let screen = intuition.OpenScreenTagList(&[]).unwrap();
    let rp = screen.rport(gfx).unwrap();
    let _ = intuition.CloseScreen(screen);
    gfx.ReadPixel(&rp, 0, 0);
}
fn main() {}
