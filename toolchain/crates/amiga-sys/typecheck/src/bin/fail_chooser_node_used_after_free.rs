//@ fail: borrow of moved value: `node`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(chooser: &Chooser) {
    let node = chooser.AllocChooserNodeA(c"Coffee").unwrap();
    chooser.FreeChooserNode(node);
    let _ = node.as_raw();
}
fn main() {}
