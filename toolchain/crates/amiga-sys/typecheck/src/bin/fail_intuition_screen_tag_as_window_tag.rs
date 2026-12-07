//@ fail: expected `WindowTag<'_, '_>`, found `ScreenTag<'_>`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition) {
    let _ = intuition.OpenWindowTagList(&[ScreenTag::Depth(2)]);
}
fn main() {}
