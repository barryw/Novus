//@ fail: borrow of moved value: `lock`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::realtime::LockType;
fn check(realtime: &Realtime) {
    // SAFETY: compile-only.
    let lock = unsafe { realtime.LockRealTime(LockType::Conductors) }.unwrap();
    realtime.UnlockRealTime(lock);
    let _ = realtime.FindConductor(&lock, c"Main");
}
fn main() {}
