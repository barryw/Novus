//@ fail: use of moved value: `forbidden`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec) {
    let forbidden = exec.Forbid();
    exec.Permit(forbidden);
    exec.Permit(forbidden);
}
fn main() {}
