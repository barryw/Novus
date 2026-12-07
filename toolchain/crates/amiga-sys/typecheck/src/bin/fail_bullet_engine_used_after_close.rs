//@ fail: borrow of moved value: `engine`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

fn check(bullet: &Bullet) {
    let engine = bullet.OpenEngine().unwrap();
    bullet.CloseEngine(engine);
    let _ = engine.as_raw();
}
fn main() {}
