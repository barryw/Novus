//@ fail: cannot move out of `request` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Intuition, Workbench};
use amiga_sys::asl::{Arg, FileTag, FontTag, Refused, Request, RequestType, ScreenModeTag};
use amiga_sys::intuition::{Overscan, TextAttr, Window};
use core::ffi::CStr;
use core::ptr::NonNull;

fn check(asl: &Asl) {
    let mut request = asl.AllocAslRequest(RequestType::File).unwrap();
    let _ = asl.AslRequest(&mut request, &[FileTag::DoMultiSelect(true)]);
    let files = request.fr_ArgList();
    asl.FreeAslRequest(request);
    drop(files.count());
}
fn main() {}
