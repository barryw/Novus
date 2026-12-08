//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Intuition, Workbench};
use amiga_sys::asl::{Arg, FileTag, FontTag, Refused, Request, RequestType, ScreenModeTag};
use amiga_sys::intuition::{Overscan, TextAttr, Window};
use core::ffi::CStr;
use core::ptr::NonNull;

fn check(raw: NonNull<t::Window>) {
    let _ = FileTag::Window(raw);
}
fn main() {}
