//@ fail: `misc` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Misc;
use amiga_sys::misc::Unit;

fn check(base: amiga_sys::misc::Base) {
    let serial;
    {
        // SAFETY: not run; the base would be that of misc.resource.
        let misc = unsafe { Misc::from_raw(base) };
        serial = misc.AllocMiscResource(Unit::SerialPort, c"typecheck");
    }
    drop(serial);
}
fn main() {}
