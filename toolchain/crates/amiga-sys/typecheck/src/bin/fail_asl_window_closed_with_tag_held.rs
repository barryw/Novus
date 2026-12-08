//@ fail: cannot move out of `window` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Intuition, Workbench};
use amiga_sys::asl::{Arg, FileTag, FontTag, Refused, Request, RequestType, ScreenModeTag};
use amiga_sys::intuition::{Overscan, TextAttr, Window};
use core::ffi::CStr;
use core::ptr::NonNull;

fn check(asl: &Asl, intuition: &Intuition) {
    let window = intuition.OpenWindowTagList(&[]).unwrap();
    let mut request = asl.AllocAslRequest(RequestType::File).unwrap();
    let tag = FileTag::Window(&window);
    intuition.CloseWindow(window);
    let _ = asl.AslRequest(&mut request, &[tag]);
}
fn main() {}
