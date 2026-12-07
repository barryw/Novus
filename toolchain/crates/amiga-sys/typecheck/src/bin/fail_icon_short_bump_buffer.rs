//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

fn check(icon: &Icon) {
    let mut buffer = [0u8; 30];
    let _ = icon.BumpRevision(&mut buffer, c"name");
}
fn main() {}
