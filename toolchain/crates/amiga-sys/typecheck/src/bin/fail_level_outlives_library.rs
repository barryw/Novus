//@ fail: returns a value referencing data owned by the current function
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check() -> Option<amiga_sys::intuition::V39<'static>> {
    let intuition = Intuition::open(39).ok()?;
    intuition.v39()
}
fn main() {}
