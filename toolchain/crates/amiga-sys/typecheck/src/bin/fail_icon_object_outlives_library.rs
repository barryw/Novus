//@ fail: `icon` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

fn check() {
    let object;
    {
        let icon = Icon::open(37).unwrap();
        object = icon.GetDiskObject(None);
    }
    drop(object);
}
fn main() {}
