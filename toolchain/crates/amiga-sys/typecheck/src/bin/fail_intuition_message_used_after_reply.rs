//@ fail: borrow of moved value: `message`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(window: &Window<'_>) {
    let message = window.get_msg().unwrap();
    message.reply();
    let _ = message.class();
}
fn main() {}
