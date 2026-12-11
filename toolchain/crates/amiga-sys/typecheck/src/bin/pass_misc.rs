//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Misc;
use amiga_sys::misc::{MiscResource, Unit};

fn check(misc: &Misc) -> Result<(), NonNull<u8>> {
    let serial: MiscResource<'_> = misc.AllocMiscResource(Unit::SerialBits, c"typecheck")?;
    let parallel = misc.AllocMiscResource(Unit::ParallelPort, c"typecheck")?;
    let unit: Unit = serial.as_raw();
    misc.FreeMiscResource(serial);
    // SAFETY: compile-only.
    let raw: Unit = unsafe { parallel.into_raw() };
    // SAFETY: into_raw gave up the unit, which this task allocated.
    let again: Option<MiscResource<'_>> = unsafe { MiscResource::from_raw(misc, raw) };
    drop(again);
    let _ = (misc.AllocMiscResource(Unit::SerialPort, c"a"), misc.AllocMiscResource(Unit::ParallelBits, c"b"));
    Ok(())
}
fn main() {}
