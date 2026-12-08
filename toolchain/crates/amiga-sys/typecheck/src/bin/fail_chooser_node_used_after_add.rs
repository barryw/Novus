//@ fail: borrow of moved value: `node`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Exec, Intuition, Layout, Listbrowser};
use amiga_sys::intuition::{Attr, BoxAttr, Class, ClassKind, EasyStruct, Handle, Labels, Method, Object, ObjectTag, Orientation, Position, StringAttr, SysRequest, Window, WindowTag};
use core::ptr::NonNull;

fn check(chooser: &Chooser) {
    let mut labels = chooser.NewList().unwrap();
    let node = chooser.AllocChooserNodeA(c"Coffee").unwrap();
    let _ = labels.AddTail(node);
    let _ = node.as_raw();
}
fn main() {}
