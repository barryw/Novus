//@ fail: the trait bound `Option<amiga_sys::expansion::ConfigDev<'_>>: From<NonNull<amiga_sys::types::ConfigDev>>` is not satisfied
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Expansion;

fn check(expansion: &Expansion, forged: NonNull<t::ConfigDev>) {
    let _ = expansion.FindConfigDev(forged, -1, -1);
}
fn main() {}
