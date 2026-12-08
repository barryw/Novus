//@ fail: `colours` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition) {
    let tag;
    {
        let colours = vec![t::ColorSpec { ColorIndex: 0, Red: 1, Green: 2, Blue: 3 }];
        tag = ScreenTag::Colors(&colours);
    }
    drop(intuition.OpenScreenTagList(&[tag]));
}
fn main() {}
