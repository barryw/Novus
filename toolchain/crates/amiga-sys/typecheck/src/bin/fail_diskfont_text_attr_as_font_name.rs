//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

fn check(diskfont: &Diskfont, attr: &mut t::TextAttr) {
    let _ = diskfont.OpenDiskFont(attr, 8, 0, 0);
}
fn main() {}
