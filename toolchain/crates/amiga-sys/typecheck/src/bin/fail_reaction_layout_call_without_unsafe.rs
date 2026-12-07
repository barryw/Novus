//@ fail: is unsafe and requires unsafe
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(layout: &amiga_sys::Layout, gadget: NonNull<t::Gadget>) {
    layout.FlushLayoutDomainCache(gadget);
}
fn main() {}
