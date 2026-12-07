//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

fn check(nv: &Nonvolatile) {
    // StoreNV reads whole units of ten bytes.
    let _ = nv.StoreNV(c"App", c"Item", &[0u8; 23], true);
}
fn main() {}
