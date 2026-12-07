//! misc.resource: ownership of the serial and parallel port hardware.

use amiga_sys::misc::Unit;
use amiga_sys::{Exec, Misc};

pub fn check() -> crate::Check {
    let exec = Exec::open(37).map_err(|error| error.to_string())?;
    // SAFETY: the name is NUL-terminated; a resource is never closed.
    let Some(base) = (unsafe { exec.OpenResource(c"misc.resource") }) else {
        println!("ndk: misc skipped");
        return Ok(());
    };
    // SAFETY: OpenResource returned the base of misc.resource, which stays.
    let misc = unsafe { Misc::from_raw(base.as_ptr().cast()) };
    let name = c"stdcheck";
    for unit in [Unit::SerialPort, Unit::SerialBits, Unit::ParallelPort, Unit::ParallelBits] {
        let held = match misc.AllocMiscResource(unit, name) {
            Ok(held) => held,
            Err(_) => {
                println!("ndk: misc unit {unit:?} is in use, skipped");
                continue;
            }
        };
        ensure!(held.as_raw() == unit);
        // A held unit is refused, and the error names its holder.
        let owner = misc.AllocMiscResource(unit, c"second").err().ok_or("a held unit was allocated again")?;
        ensure!(owner.as_ptr().cast_const() == name.as_ptr().cast());
        // Dropping frees.
        drop(held);
        let again = misc.AllocMiscResource(unit, name).map_err(|_| "a dropped unit stayed allocated")?;
        // So does FreeMiscResource.
        misc.FreeMiscResource(again);
        let raw = misc.AllocMiscResource(unit, name).map_err(|_| "a freed unit stayed allocated")?.into_raw();
        // into_raw keeps the unit allocated until the raw vector frees it.
        ensure!(misc.AllocMiscResource(unit, name).is_err());
        // SAFETY: this task allocated the unit and frees it once.
        unsafe { amiga_sys::misc::FreeMiscResource(misc.as_raw(), raw as u32) };
        ensure!(misc.AllocMiscResource(unit, name).is_ok());
    }
    Ok(())
}
