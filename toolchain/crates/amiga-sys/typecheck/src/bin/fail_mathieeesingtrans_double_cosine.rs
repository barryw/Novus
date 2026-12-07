//@ fail: expected `&mut f32`, found `&mut f64`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Mathieeesingtrans;

fn check(trans: &Mathieeesingtrans) -> f32 {
    let mut cosine = 0.0f64;
    trans.IEEESPSincos(&mut cosine, 0.5)
}
fn main() {}
