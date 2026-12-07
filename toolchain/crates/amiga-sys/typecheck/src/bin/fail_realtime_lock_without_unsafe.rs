//@ fail: is unsafe and requires unsafe block
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::realtime::LockType;
fn check(realtime: &Realtime) {
    let lock = realtime.LockRealTime(LockType::Conductors);
}
fn main() {}
