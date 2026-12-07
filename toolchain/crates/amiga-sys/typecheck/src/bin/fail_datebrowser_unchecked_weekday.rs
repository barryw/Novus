//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(datebrowser: &Datebrowser) -> u16 {
    datebrowser.JulianWeekDay(29, 2, 2024)
}
fn main() {}
