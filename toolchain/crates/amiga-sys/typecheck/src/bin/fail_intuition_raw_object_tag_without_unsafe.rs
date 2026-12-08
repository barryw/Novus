//@ fail: is unsafe and requires unsafe
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Exec, Intuition, Layout, Listbrowser};
use amiga_sys::intuition::{Attr, BoxAttr, Class, ClassKind, EasyStruct, Handle, Labels, Method, Object, ObjectTag, Orientation, Position, StringAttr, SysRequest, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, object: &mut Object<'_>) {
    intuition.SetAttrsA(object, object.handle(), [ObjectTag::raw(t::ICA_TARGET, 0)]);
}
fn main() {}
