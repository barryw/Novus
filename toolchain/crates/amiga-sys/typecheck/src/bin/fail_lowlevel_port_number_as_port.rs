//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

fn check(lowlevel: &Lowlevel) {
    let state = lowlevel.ReadJoyPort(1);
}
fn main() {}
