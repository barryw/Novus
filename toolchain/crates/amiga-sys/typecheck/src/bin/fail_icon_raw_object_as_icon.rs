//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

fn check(icon: &Icon, raw: &t::DiskObject) {
    let _ = icon.PutDiskObject(c"RAM:x", raw);
}
fn main() {}
