//@ fail: is unsafe and requires unsafe
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec, task: NonNull<t::Task>) {
    exec.Signal(task, t::SIGBREAKF_CTRL_C);
}
fn main() {}
