//@ fail: expected `RequestType`, found integer
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

fn check(asl: &Asl) {
    let _ = asl.AllocAslRequest(0);
}
fn main() {}
