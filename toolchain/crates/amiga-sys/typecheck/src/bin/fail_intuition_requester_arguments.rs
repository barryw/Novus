//@ fail: this method takes 3 arguments but 4 arguments were supplied
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, name: &core::ffi::CStr) {
    let text = EasyStruct { title: None, text: c"Insert %s", gadgets: c"OK" };
    let _ = intuition.EasyRequestArgs(None, &text, None, name);
}
fn main() {}
