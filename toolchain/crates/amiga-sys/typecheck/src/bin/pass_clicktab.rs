//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(clicktab: &Clicktab, text: &core::ffi::CStr) -> Option<NonNull<t::Node>> {
    let class: Option<amiga_sys::intuition::Class<'_>> = clicktab.CLICKTAB_GetClass();
    let mut tabs: amiga_sys::clicktab::List<'_> = clicktab.NewList()?;
    let _: Result<(), amiga_sys::clicktab::Node<'_>> = tabs.AddTail(clicktab.AllocClickTabNodeA(text, 0)?);
    let node = clicktab.AllocClickTabNodeA(text, -1)?;
    let raw: NonNull<t::Node> = node.as_raw();
    clicktab.FreeClickTabNode(node);
    let kept = clicktab.AllocClickTabNodeA(c"static", 3)?.into_raw();
    // SAFETY: compile-only.
    let again = unsafe { amiga_sys::clicktab::Node::from_raw(clicktab, kept) };
    drop(again);
    Some(raw)
}
fn main() {}
