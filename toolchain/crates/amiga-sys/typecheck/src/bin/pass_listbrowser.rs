//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(listbrowser: &Listbrowser, name: &core::ffi::CStr) -> Option<NonNull<t::Node>> {
    let class: Option<NonNull<t::Class>> = listbrowser.LISTBROWSER_GetClass();
    let node = listbrowser.AllocListBrowserNodeA(&[name, c"1024"])?;
    let raw: NonNull<t::Node> = node.as_raw();
    listbrowser.FreeListBrowserNode(node);
    let columns = [name; 3];
    let kept = listbrowser.AllocListBrowserNodeA(&columns[..2])?.into_raw();
    // SAFETY: compile-only.
    let again = unsafe { amiga_sys::listbrowser::Node::from_raw(listbrowser, kept) };
    drop(again);
    if let Some(v45) = listbrowser.v45() {
        // SAFETY: compile-only.
        unsafe { v45.ListBrowserClearAll(None) };
    }
    Some(raw)
}
fn main() {}
