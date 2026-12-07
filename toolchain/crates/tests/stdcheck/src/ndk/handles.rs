//! Device and resource handles: how they open and what closing gives back.

use amiga_sys::types as t;
use amiga_sys::{Battclock, Exec, Misc, Potgo, Timer};

pub fn check() -> crate::Check {
    let exec = Exec::open(37).map_err(|error| error.to_string())?;
    // SAFETY: AvailMem takes any requirements.
    let free = || unsafe { exec.AvailMem(t::MEMF_PUBLIC) };

    // A device handle owns the request it opened the device with.
    let before = free();
    let timer = Timer::open(t::UNIT_VBLANK, 0).map_err(|error| error.to_string())?;
    ensure!(timer.version() >= 36);
    // SAFETY: the base is open; lib_OpenCnt is read, not written.
    let open_count = || unsafe { (*timer.as_raw().cast::<t::Library>()).lib_OpenCnt };
    let count = open_count();
    let second = Timer::open(t::UNIT_MICROHZ, 0).map_err(|error| error.to_string())?;
    ensure!(second.as_raw() == timer.as_raw() && open_count() == count + 1);
    drop(second);
    ensure!(open_count() == count);
    drop(timer);
    ensure!(free() == before);

    // No such unit: an error, and nothing kept.
    let error = Timer::open(999, 0).err().ok_or("timer.device unit 999 opened")?;
    ensure!(error.to_string() == "cannot open timer.device");
    ensure!(free() == before);

    // Resources are found, not opened: there is nothing to give back.
    let potgo = Potgo::open().map_err(|error| error.to_string())?;
    ensure!(!potgo.as_raw().is_null());
    ensure!(Misc::open().is_ok());
    // A machine without a battery-backed clock has no battclock.resource.
    if let Err(error) = Battclock::open() {
        ensure!(error.to_string() == "cannot open battclock.resource");
    }
    Ok(())
}
