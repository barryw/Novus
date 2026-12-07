//@ fail: `bytes` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::datatypes::DataSource;
fn check(datatypes: &Datatypes) {
    let kind;
    {
        let bytes = [0u8; 64];
        kind = datatypes.ObtainDataTypeA(DataSource::Memory(&bytes));
    }
    drop(kind);
}
fn main() {}
