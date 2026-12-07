//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(chooser: &Chooser, text: &core::ffi::CStr) -> Option<NonNull<t::Node>> {
    let class: Option<NonNull<t::Class>> = chooser.CHOOSER_GetClass();
    let node = chooser.AllocChooserNodeA(text)?;
    let raw: NonNull<t::Node> = node.as_raw();
    chooser.FreeChooserNode(node);
    let kept = chooser.AllocChooserNodeA(c"static")?.into_raw();
    // SAFETY: compile-only.
    let again = unsafe { amiga_sys::chooser::Node::from_raw(chooser, kept) };
    drop(again);
    Some(raw)
}
fn main() {}
