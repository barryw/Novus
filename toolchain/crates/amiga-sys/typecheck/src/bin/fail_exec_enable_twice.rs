//@ fail: use of moved value: `disabled`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec) {
    let disabled = exec.Disable();
    exec.Enable(disabled);
    exec.Enable(disabled);
}
fn main() {}
