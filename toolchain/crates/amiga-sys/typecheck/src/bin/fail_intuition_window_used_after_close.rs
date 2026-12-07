//@ fail: borrow of moved value: `window`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition) {
    let window = intuition.OpenWindowTagList(&[]).unwrap();
    intuition.CloseWindow(window);
    intuition.WindowToFront(&window);
}
fn main() {}
