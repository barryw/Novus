//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

fn check(diskfont: &Diskfont) {
    let mut buffer = [0u8; 512];
    let _ = diskfont.AvailFonts(&mut buffer[1..], t::AFF_MEMORY);
}
fn main() {}
