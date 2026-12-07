//@ fail: unused `Result` that must be used
#![allow(unused)]
#![deny(unused_must_use)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition) {
    intuition.EasyRequestArgs(None, &EasyStruct { title: None, text: c"text", gadgets: c"OK" }, None);
}
fn main() {}
