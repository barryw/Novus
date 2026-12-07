//@ fail: `bytes` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Misc;
use amiga_sys::misc::Unit;

fn check(misc: &Misc) {
    let serial;
    {
        let bytes = *b"typecheck\0";
        let name = core::ffi::CStr::from_bytes_with_nul(&bytes).unwrap();
        serial = misc.AllocMiscResource(Unit::SerialPort, name);
    }
    drop(serial);
}
fn main() {}
