//@ fail: cannot move out of `window` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Exec, Intuition, Layout, Listbrowser};
use amiga_sys::intuition::{Attr, BoxAttr, Class, ClassKind, EasyStruct, Handle, Labels, Method, Object, ObjectTag, Orientation, Position, StringAttr, SysRequest, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, window: Window<'_>) {
    let text = EasyStruct { title: None, text: c"Working...", gadgets: c"Stop" };
    let request = intuition.BuildEasyRequestArgs(&window, &text, 0).unwrap();
    intuition.CloseWindow(window);
    let _ = intuition.SysReqHandler(&request, None, false);
}
fn main() {}
