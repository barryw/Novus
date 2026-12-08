//@ fail: cannot borrow `*object` as mutable more than once at a time
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Exec, Intuition, Layout, Listbrowser};
use amiga_sys::intuition::{Attr, BoxAttr, Class, ClassKind, EasyStruct, Handle, Labels, Method, Object, ObjectTag, Orientation, Position, StringAttr, SysRequest, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, object: &mut Object<'_>) {
    let window = object.WM_OPEN().unwrap();
    object.DoMethodA(object.handle(), Method::WM_CLOSE);
    intuition.WindowToFront(window);
}
fn main() {}
