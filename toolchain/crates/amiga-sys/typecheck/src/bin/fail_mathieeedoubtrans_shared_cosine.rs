//@ fail: types differ in mutability
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Mathieeedoubtrans;

fn check(trans: &Mathieeedoubtrans) -> f64 {
    let cosine = 0.0f64;
    trans.IEEEDPSincos(&cosine, 0.5)
}
fn main() {}
