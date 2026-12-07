//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

fn check(lowlevel: &Lowlevel) {
    let keys = [t::KeyQuery { kq_KeyCode: 0x45, kq_Pressed: 0 }; 2];
    lowlevel.QueryKeys(&keys);
}
fn main() {}
