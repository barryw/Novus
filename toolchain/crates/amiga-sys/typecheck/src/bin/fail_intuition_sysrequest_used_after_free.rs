//@ fail: borrow of moved value: `request`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Exec, Intuition, Layout, Listbrowser};
use amiga_sys::intuition::{Attr, BoxAttr, Class, ClassKind, EasyStruct, Handle, Labels, Method, Object, ObjectTag, Orientation, Position, StringAttr, SysRequest, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, request: SysRequest<'_>) {
    intuition.FreeSysRequest(request);
    let _ = intuition.SysReqHandler(&request, None, false);
}
fn main() {}
