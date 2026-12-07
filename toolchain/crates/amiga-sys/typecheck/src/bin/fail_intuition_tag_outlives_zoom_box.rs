//@ fail: `zoom` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition) {
    let tag;
    {
        let zoom = [0, 0, 100, 50];
        tag = WindowTag::Zoom(&zoom);
    }
    drop(intuition.OpenWindowTagList(&[tag]));
}
fn main() {}
