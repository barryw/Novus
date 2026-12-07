//@ fail: `rexx` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check() {
    let lock;
    {
        let rexx = Rexxsyslib::open(37).unwrap();
        // SAFETY: compile-only.
        lock = unsafe { rexx.LockRexxBase() };
    }
    drop(lock);
}
fn main() {}
