//@ fail: `list` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

fn check(nv: &Nonvolatile) {
    let name;
    {
        let list = nv.GetNVList(c"App", true).unwrap();
        name = list.iter().next().unwrap().name;
    }
    let _ = name.to_bytes();
}
fn main() {}
