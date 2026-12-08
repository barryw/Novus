//@ fail: cannot move out of `screen` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, gfx: &Graphics) {
    let screen = intuition.LockPubScreen(None).unwrap();
    let bitmap = screen.bitmap(gfx).unwrap();
    intuition.UnlockPubScreen(screen);
    let own = gfx.InitBitMap(2, 16, 16).unwrap();
    gfx.BltBitMap(&bitmap, 0, 0, &own, 0, 0, 16, 16, 0xC0, 0xFF);
}
fn main() {}
