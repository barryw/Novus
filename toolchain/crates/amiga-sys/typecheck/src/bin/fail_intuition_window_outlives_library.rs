//@ fail: cannot return value referencing local variable `intuition`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check() -> Window<'static> {
    let intuition = Intuition::open(37).unwrap();
    intuition.OpenWindowTagList(&[]).unwrap()
}
fn main() {}
