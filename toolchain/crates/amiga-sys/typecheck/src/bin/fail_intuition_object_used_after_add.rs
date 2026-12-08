//@ fail: borrow of moved value: `button`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Exec, Intuition, Layout, Listbrowser};
use amiga_sys::intuition::{Attr, BoxAttr, Class, ClassKind, EasyStruct, Handle, Labels, Method, Object, ObjectTag, Orientation, Position, StringAttr, SysRequest, Window, WindowTag};
use core::ptr::NonNull;

fn check<'a>(intuition: &'a Intuition, layout: &'a Layout, button: Object<'a>) {
    let group = intuition.NewObjectA(layout.LAYOUT_GetClass().unwrap(), [ObjectTag::LAYOUT_AddChild(button)]);
    // The group disposes of the button: only its handle is left to the program.
    let _ = button.handle();
}
fn main() {}
