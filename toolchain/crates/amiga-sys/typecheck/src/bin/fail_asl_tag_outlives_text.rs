//@ fail: `title` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Intuition, Workbench};
use amiga_sys::asl::{Arg, FileTag, FontTag, Refused, Request, RequestType, ScreenModeTag};
use amiga_sys::intuition::{Overscan, TextAttr, Window};
use core::ffi::CStr;
use core::ptr::NonNull;

fn check(asl: &Asl) {
    let mut request = asl.AllocAslRequest(RequestType::File).unwrap();
    let tag;
    {
        let title = std::ffi::CString::new("gone").unwrap();
        tag = FileTag::TitleText(&title);
    }
    let _ = asl.AslRequest(&mut request, &[tag]);
}
fn main() {}
