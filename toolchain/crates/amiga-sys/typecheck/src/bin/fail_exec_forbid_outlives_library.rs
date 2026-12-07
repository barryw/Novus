//@ fail: `exec` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check() {
    let forbidden;
    {
        let exec = Exec::open(37).unwrap();
        forbidden = exec.Forbid();
    }
    drop(forbidden);
}
fn main() {}
