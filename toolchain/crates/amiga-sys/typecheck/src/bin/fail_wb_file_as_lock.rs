//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

use amiga_sys::dos::OpenMode;

fn check(workbench: &Workbench, dos: &Dos) {
    let file = dos.Open(c"RAM:x", OpenMode::Old).unwrap();
    workbench.UpdateWorkbench(c"file", &file, amiga_sys::wb::Update::Added);
}
fn main() {}
