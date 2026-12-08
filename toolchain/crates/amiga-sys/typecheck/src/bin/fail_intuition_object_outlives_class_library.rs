//@ fail: `layout` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Exec, Intuition, Layout, Listbrowser};
use amiga_sys::intuition::{Attr, BoxAttr, Class, ClassKind, EasyStruct, Handle, Labels, Method, Object, ObjectTag, Orientation, Position, StringAttr, SysRequest, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition) {
    let group;
    {
        let layout = Layout::open(44).unwrap();
        group = intuition.NewObjectA(layout.LAYOUT_GetClass().unwrap(), []);
    }
    drop(group);
}
fn main() {}
