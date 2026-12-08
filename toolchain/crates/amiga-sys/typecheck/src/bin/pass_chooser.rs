//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(chooser: &Chooser, text: &core::ffi::CStr) -> Option<NonNull<t::Node>> {
    let class: Option<amiga_sys::intuition::Class<'_>> = chooser.CHOOSER_GetClass();
    let mut labels: amiga_sys::chooser::List<'_> = chooser.NewList()?;
    {
        // The node copies its text.
        let bytes = [b'a', 0];
        let short = chooser.AllocChooserNodeA(core::ffi::CStr::from_bytes_with_nul(&bytes).ok()?)?;
        let _: Result<(), amiga_sys::chooser::Node<'_>> = labels.AddTail(short);
    }
    let (_, _, _): (usize, bool, NonNull<t::List>) = (labels.len(), labels.is_empty(), labels.as_raw());
    let header = labels.into_raw();
    // SAFETY: compile-only.
    let labels = unsafe { amiga_sys::chooser::List::from_raw(chooser, header, 0) };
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
