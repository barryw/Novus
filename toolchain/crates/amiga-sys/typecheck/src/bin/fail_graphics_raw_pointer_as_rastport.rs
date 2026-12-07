//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics, window: NonNull<t::Window>) {
    // SAFETY: compile-only.
    let port: *mut t::RastPort = unsafe { (*window.as_ptr()).RPort };
    gfx.Move(port, 1, 2);
}
fn main() {}
