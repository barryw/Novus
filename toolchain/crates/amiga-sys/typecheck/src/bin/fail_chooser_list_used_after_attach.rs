//@ fail: borrow of moved value: `labels`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Exec, Intuition, Layout, Listbrowser};
use amiga_sys::intuition::{Attr, BoxAttr, Class, ClassKind, EasyStruct, Handle, Labels, Method, Object, ObjectTag, Orientation, Position, StringAttr, SysRequest, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, chooser: &Chooser) {
    let labels = chooser.NewList().unwrap();
    let gadget = intuition.NewObjectA(chooser.CHOOSER_GetClass().unwrap(), [ObjectTag::CHOOSER_Labels(labels)]);
    let _ = labels.len();
}
fn main() {}
