//@ fail: `datatypes` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

fn check() {
    let text;
    {
        let datatypes = Datatypes::open(39).unwrap();
        text = datatypes.GetDTString(t::DTERROR_UNKNOWN_DATATYPE);
    }
    drop(text);
}
fn main() {}
