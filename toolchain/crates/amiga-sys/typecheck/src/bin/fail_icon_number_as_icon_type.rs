//@ fail: expected `IconType`, found integer
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

fn check(icon: &Icon) {
    let _ = icon.GetDefDiskObject(3);
}
fn main() {}
