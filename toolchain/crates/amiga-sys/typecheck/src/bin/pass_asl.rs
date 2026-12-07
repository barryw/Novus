//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

use amiga_sys::asl::{Request, RequestType};

fn check(asl: &Asl) {
    let file: Option<Request<'_>> = asl.AllocAslRequest(RequestType::File);
    let font = asl.AllocAslRequest(RequestType::Font).unwrap();
    let mode = asl.AllocAslRequest(RequestType::ScreenMode).unwrap();
    let raw: NonNull<core::ffi::c_void> = font.as_raw();
    let kind: RequestType = font.kind();
    asl.FreeAslRequest(font);
    let kept = mode.into_raw();
    // SAFETY: compile-only.
    let again = unsafe { Request::from_raw(asl, kept, RequestType::ScreenMode) };
    // SAFETY: compile-only.
    let chosen: bool = unsafe { asl.AslRequest(again.as_raw().as_ptr(), None) };
    drop(again);
}
fn main() {}
