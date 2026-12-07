//@ fail: borrow of moved value: `info`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, screen: &Screen<'_>) {
    let info = intuition.GetScreenDrawInfo(screen).unwrap();
    intuition.FreeScreenDrawInfo(info);
    let _ = info.depth();
}
fn main() {}
