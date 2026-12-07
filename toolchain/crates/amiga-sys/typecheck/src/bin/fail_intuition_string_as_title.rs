//@ fail: expected `Title<'_>`, found `&CStr`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, window: &Window<'_>) {
    intuition.SetWindowTitles(window, c"title", c"screen");
}
fn main() {}
