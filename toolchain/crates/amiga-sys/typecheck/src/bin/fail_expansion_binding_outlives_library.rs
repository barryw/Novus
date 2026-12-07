//@ fail: `expansion` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Expansion;

fn check() {
    let binding;
    {
        let expansion = Expansion::open(37).unwrap();
        binding = expansion.ObtainConfigBinding();
    }
    drop(binding);
}
fn main() {}
