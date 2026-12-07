//@ fail: cannot move out of `object` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

fn check(icon: &Icon) {
    let object = icon.GetDiskObject(c"SYS:Disk").unwrap();
    let value = icon.FindToolType(&object, c"LANGUAGE");
    icon.FreeDiskObject(object);
    let _ = value.map(|value| value.to_bytes().len());
}
fn main() {}
