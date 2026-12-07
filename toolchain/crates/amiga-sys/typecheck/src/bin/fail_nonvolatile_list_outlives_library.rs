//@ fail: `nv` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

fn check() {
    let list;
    {
        let nv = Nonvolatile::open(40).unwrap();
        list = nv.GetNVList(c"App", true);
    }
    drop(list);
}
fn main() {}
