//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(radiobutton: &Radiobutton, chooser: &Chooser) {
    let node = chooser.AllocChooserNodeA(c"Coffee").unwrap();
    radiobutton.FreeRadioButtonNode(node);
}
fn main() {}
