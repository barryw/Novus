//@ fail: RequestTag` is not satisfied
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Intuition, Workbench};
use amiga_sys::asl::{Arg, FileTag, FontTag, Refused, Request, RequestType, ScreenModeTag};
use amiga_sys::intuition::{Overscan, TextAttr, Window};
use core::ffi::CStr;
use core::ptr::NonNull;

fn check(asl: &Asl, hook: u32) {
    let mut request = asl.AllocAslRequest(RequestType::File).unwrap();
    // A raw tag could carry a hook or a dangling pointer.
    let _ = asl.AslRequest(&mut request, &[t::TagItem { ti_Tag: t::ASLFR_FilterFunc, ti_Data: hook }]);
}
fn main() {}
