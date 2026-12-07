//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec, window: NonNull<t::Window>) {
    // SAFETY: compile-only.
    let port = unsafe { (*window.as_ptr()).UserPort };
    let _ = exec.GetMsg(port);
}
fn main() {}
