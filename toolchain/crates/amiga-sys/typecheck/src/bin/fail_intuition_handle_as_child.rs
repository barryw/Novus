//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Exec, Intuition, Layout, Listbrowser};
use amiga_sys::intuition::{Attr, BoxAttr, Class, ClassKind, EasyStruct, Handle, Labels, Method, Object, ObjectTag, Orientation, Position, StringAttr, SysRequest, Window, WindowTag};
use core::ptr::NonNull;

fn check<'a>(intuition: &'a Intuition, layout: &'a Layout, button: &Object<'a>) {
    // A handle does not own its object, so it cannot give it away.
    let _ = intuition.NewObjectA(layout.LAYOUT_GetClass().unwrap(), [ObjectTag::LAYOUT_AddChild(button.handle())]);
}
fn main() {}
