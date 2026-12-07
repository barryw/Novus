//@ fail: `diskfont` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

fn check() {
    let font;
    {
        let diskfont = Diskfont::open(37).unwrap();
        font = diskfont.OpenDiskFont(c"topaz.font", 8, 0, 0);
    }
    drop(font);
}
fn main() {}
