//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(radiobutton: &Radiobutton, label: &core::ffi::CStr) -> Option<NonNull<t::Node>> {
    let class: Option<NonNull<t::Class>> = radiobutton.RADIOBUTTON_GetClass();
    let node = radiobutton.AllocRadioButtonNodeA(-128, label)?;
    let raw: NonNull<t::Node> = node.as_raw();
    radiobutton.FreeRadioButtonNode(node);
    // SAFETY: compile-only.
    let kept = unsafe { radiobutton.AllocRadioButtonNodeA(127, c"static")?.into_raw() };
    // SAFETY: compile-only.
    let again = unsafe { amiga_sys::radiobutton::Node::from_raw(radiobutton, kept) }?;
    drop(again);
    Some(raw)
}
fn main() {}
