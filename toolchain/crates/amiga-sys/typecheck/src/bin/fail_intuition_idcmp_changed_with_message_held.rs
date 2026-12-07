//@ fail: cannot borrow `window` as mutable because it is also borrowed as immutable
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, mut window: Window<'_>) {
    let message = window.get_msg();
    intuition.ModifyIDCMP(&mut window, 0);
    drop(message);
}
fn main() {}
