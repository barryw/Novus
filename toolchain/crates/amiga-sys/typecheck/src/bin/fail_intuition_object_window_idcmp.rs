//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Exec, Intuition, Layout, Listbrowser};
use amiga_sys::intuition::{Attr, BoxAttr, Class, ClassKind, EasyStruct, Handle, Labels, Method, Object, ObjectTag, Orientation, Position, StringAttr, SysRequest, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, object: &mut Object<'_>) {
    // window.class owns the window's port: the guard is only lent shared.
    intuition.ModifyIDCMP(object.WM_OPEN().unwrap(), 0);
}
fn main() {}
