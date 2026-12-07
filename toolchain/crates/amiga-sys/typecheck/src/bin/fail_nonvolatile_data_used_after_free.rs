//@ fail: borrow of moved value: `data`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

fn check(nv: &Nonvolatile) {
    let data = nv.GetCopyNV(c"App", c"Item", true).unwrap();
    nv.FreeNVData(data);
    let _ = data.as_slice();
}
fn main() {}
