//@ fail: `bytes` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Misc;
use amiga_sys::misc::Unit;

fn check(misc: &Misc) {
    let bytes = *b"typecheck\0";
    let name = core::ffi::CStr::from_bytes_with_nul(&bytes).unwrap();
    // A leaked guard leaves the resource holding the name for good.
    core::mem::forget(misc.AllocMiscResource(Unit::SerialPort, name));
}
fn main() {}
