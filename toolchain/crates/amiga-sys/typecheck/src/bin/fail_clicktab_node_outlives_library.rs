//@ fail: `clicktab` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check() {
    let node;
    {
        let clicktab = Clicktab::open(0).unwrap();
        node = clicktab.AllocClickTabNodeA(c"General", 0);
    }
    drop(node);
}
fn main() {}
