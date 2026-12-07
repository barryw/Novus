//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(button: &amiga_sys::Button) -> *mut t::Class {
    button.BUTTON_GetClass()
}
fn main() {}
