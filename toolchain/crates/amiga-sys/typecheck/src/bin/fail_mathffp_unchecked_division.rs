//@ fail: expected `u32`, found `Option<u32>`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Mathffp;

fn check(ffp: &Mathffp) -> i32 {
    ffp.SPFix(ffp.SPDiv(ffp.SPFlt(0), ffp.SPFlt(6)))
}
fn main() {}
