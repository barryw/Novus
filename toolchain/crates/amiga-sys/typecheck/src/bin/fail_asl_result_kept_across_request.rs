//@ fail: cannot borrow `request` as mutable because it is also borrowed as immutable
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Intuition, Workbench};
use amiga_sys::asl::{Arg, FileTag, FontTag, Refused, Request, RequestType, ScreenModeTag};
use amiga_sys::intuition::{Overscan, TextAttr, Window};
use core::ffi::CStr;
use core::ptr::NonNull;

fn check(asl: &Asl) {
    let mut request = asl.AllocAslRequest(RequestType::File).unwrap();
    let _ = asl.AslRequest(&mut request, &[FileTag::TitleText(c"Open")]);
    let file = request.fr_File();
    // The next request replaces what the requester's strings point to.
    let _ = asl.AslRequest(&mut request, &[FileTag::TitleText(c"Open")]);
    drop(file);
}
fn main() {}
