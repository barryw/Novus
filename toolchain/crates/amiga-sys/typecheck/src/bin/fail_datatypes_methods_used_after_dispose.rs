//@ fail: cannot move out of `object` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

fn check(datatypes: &Datatypes) {
    let object = datatypes.NewDTObjectA(c"RAM:x", None).unwrap();
    let methods = datatypes.GetDTMethods(&object);
    datatypes.DisposeDTObject(object);
    let _ = methods.len();
}
fn main() {}
