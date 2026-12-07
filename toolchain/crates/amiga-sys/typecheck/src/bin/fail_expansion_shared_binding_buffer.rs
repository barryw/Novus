//@ fail: types differ in mutability
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Expansion;

fn check(expansion: &Expansion, current: &t::CurrentBinding) {
    let _ = expansion.GetCurrentBinding(current);
}
fn main() {}
