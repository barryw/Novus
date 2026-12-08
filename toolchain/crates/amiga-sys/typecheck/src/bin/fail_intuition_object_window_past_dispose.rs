//@ fail: cannot move out of `object` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Exec, Intuition, Layout, Listbrowser};
use amiga_sys::intuition::{Attr, BoxAttr, Class, ClassKind, EasyStruct, Handle, Labels, Method, Object, ObjectTag, Orientation, Position, StringAttr, SysRequest, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, object: Object<'_>) {
    let window = object.window().unwrap();
    intuition.DisposeObject(object);
    intuition.WindowToFront(window);
}
fn main() {}
