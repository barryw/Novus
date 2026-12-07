//@ fail: literal out of range for `i8`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(radiobutton: &Radiobutton) {
    let _ = radiobutton.AllocRadioButtonNodeA(300, c"Stereo");
}
fn main() {}
