//@ fail: borrow of moved value: `object`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

fn check(icon: &Icon) {
    let object = icon.GetDiskObject(None).unwrap();
    icon.FreeDiskObject(object);
    let _ = object.as_raw();
}
fn main() {}
