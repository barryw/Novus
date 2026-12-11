//@ fail: use of moved value: `binding`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Expansion;

fn check(expansion: &Expansion) {
    let binding = expansion.ObtainConfigBinding().unwrap();
    expansion.ReleaseConfigBinding(binding);
    expansion.ReleaseConfigBinding(binding);
}
fn main() {}
