//@ fail: cannot move out of `gfx` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

fn check(diskfont: &Diskfont, gfx: amiga_sys::Graphics) {
    let font = diskfont.OpenDiskFont(c"topaz.font", 8, 0, 0).unwrap().into_text_font(&gfx);
    drop(gfx);
    drop(font);
}
fn main() {}
