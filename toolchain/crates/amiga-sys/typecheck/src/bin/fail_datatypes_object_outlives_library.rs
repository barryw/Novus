//@ fail: `datatypes` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

fn check() {
    let object;
    {
        let datatypes = Datatypes::open(40).unwrap();
        object = datatypes.NewDTObjectA(c"RAM:x", None);
    }
    drop(object);
}
fn main() {}
