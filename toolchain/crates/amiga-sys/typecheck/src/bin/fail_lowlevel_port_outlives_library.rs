//@ fail: `lowlevel` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

fn check() {
    let port;
    {
        let lowlevel = Lowlevel::open(40).unwrap();
        port = amiga_sys::lowlevel::JoyPort::new(&lowlevel, 1);
    }
    drop(port);
}
fn main() {}
