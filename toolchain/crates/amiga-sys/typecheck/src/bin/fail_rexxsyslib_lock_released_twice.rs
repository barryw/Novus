//@ fail: use of moved value: `lock`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(rexx: &Rexxsyslib) {
    // SAFETY: compile-only.
    let lock = unsafe { rexx.LockRexxBase() }.unwrap();
    rexx.UnlockRexxBase(lock);
    rexx.UnlockRexxBase(lock);
}
fn main() {}
