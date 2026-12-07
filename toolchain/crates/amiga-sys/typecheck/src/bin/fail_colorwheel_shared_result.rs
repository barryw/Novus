//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(colorwheel: &Colorwheel, hsb: &t::ColorWheelHSB, rgb: &t::ColorWheelRGB) {
    colorwheel.ConvertHSBToRGB(hsb, rgb);
}
fn main() {}
