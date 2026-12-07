//@ fail: use of moved value: `node`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(listbrowser: &Listbrowser) {
    let node = listbrowser.AllocListBrowserNodeA(&[c"name"]).unwrap();
    drop(node);
    listbrowser.FreeListBrowserNode(node);
}
fn main() {}
