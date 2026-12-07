//@ fail: expected `Update`, found integer
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

use amiga_sys::dos::Access;

fn check(workbench: &Workbench, dos: &Dos) {
    let drawer = dos.Lock(c"RAM:", Access::Read).unwrap();
    workbench.UpdateWorkbench(c"file", &drawer, 1);
}
fn main() {}
