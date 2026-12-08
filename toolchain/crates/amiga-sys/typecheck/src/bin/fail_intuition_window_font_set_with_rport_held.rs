//@ fail: cannot borrow `window` as mutable because it is also borrowed as immutable
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, gfx: &Graphics) {
    let mut window = intuition.OpenWindowTagList(&[]).unwrap();
    let rp = window.rport(gfx);
    window.set_font(gfx.OpenFont(c"topaz.font", 9, 0, 0).unwrap());
    gfx.Text(&rp, b"in which font?");
}
fn main() {}
