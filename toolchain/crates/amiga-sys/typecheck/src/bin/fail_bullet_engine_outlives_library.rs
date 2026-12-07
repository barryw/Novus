//@ fail: `bullet` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

fn check() {
    let engine;
    {
        let bullet = Bullet::open(37).unwrap();
        engine = bullet.OpenEngine();
    }
    drop(engine);
}
fn main() {}
