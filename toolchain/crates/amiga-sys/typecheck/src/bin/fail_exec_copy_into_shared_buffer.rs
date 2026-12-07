//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec, from: &[u8], to: &[u8]) {
    exec.CopyMem(from, to);
}
fn main() {}
