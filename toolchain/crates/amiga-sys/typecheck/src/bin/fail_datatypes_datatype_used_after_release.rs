//@ fail: borrow of moved value: `kind`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::datatypes::DataSource;
fn check(datatypes: &Datatypes, lock: &amiga_sys::dos::Lock<'_>) {
    let kind = datatypes.ObtainDataTypeA(DataSource::File(lock)).unwrap();
    datatypes.ReleaseDataType(kind);
    let _ = kind.name();
}
fn main() {}
