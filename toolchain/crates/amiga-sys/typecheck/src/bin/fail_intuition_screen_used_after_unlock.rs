//@ fail: borrow of moved value: `screen`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition) {
    let screen = intuition.LockPubScreen(None).unwrap();
    intuition.UnlockPubScreen(screen);
    intuition.ScreenToFront(&screen);
}
fn main() {}
