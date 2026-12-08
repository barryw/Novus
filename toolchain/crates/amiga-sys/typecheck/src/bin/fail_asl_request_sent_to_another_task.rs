//@ fail: cannot be shared between threads safely
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Intuition, Workbench};
use amiga_sys::asl::{Arg, FileTag, FontTag, Refused, Request, RequestType, ScreenModeTag};
use amiga_sys::intuition::{Overscan, TextAttr, Window};
use core::ffi::CStr;
use core::ptr::NonNull;

fn check(asl: &'static Asl) {
    let request = asl.AllocAslRequest(RequestType::File).unwrap();
    // A requester belongs to the process that allocated it.
    std::thread::spawn(move || drop(request));
}
fn main() {}
