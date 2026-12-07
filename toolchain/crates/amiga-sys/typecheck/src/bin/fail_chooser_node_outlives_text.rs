//@ fail: `bytes` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(chooser: &Chooser) {
    let node;
    {
        let bytes = [b'a', 0];
        node = chooser.AllocChooserNodeA(core::ffi::CStr::from_bytes_with_nul(&bytes).unwrap());
    }
    drop(node);
}
fn main() {}
