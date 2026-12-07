//! Device and resource handles: how they open and what closing gives back.

use amiga_sys::types as t;
use amiga_sys::{Battclock, Console, Exec, Input, Misc, Potgo, Timer};

pub fn check() -> crate::Check {
    let exec = Exec::open(37).map_err(|error| error.to_string())?;
    // SAFETY: AvailMem takes any requirements.
    let free = || unsafe { exec.AvailMem(t::MEMF_PUBLIC) };

    // A device handle closes the unit it opened.
    let timer = Timer::open().map_err(|error| error.to_string())?;
    ensure!(timer.version() >= 36);
    // SAFETY: the base is open; lib_OpenCnt is read, not written.
    let open_count = || unsafe { (*timer.as_raw().cast::<t::Library>()).lib_OpenCnt };
    let count = open_count();
    let second = Timer::open().map_err(|error| error.to_string())?;
    ensure!(second.as_raw() == timer.as_raw() && open_count() == count + 1);
    drop(second);
    ensure!(open_count() == count);

    // Closing gives back the 128-byte request: 500 kept would lose 64 KB.
    // Other tasks allocate and free meanwhile, so the comparison has slack.
    let before = free();
    for _ in 0..500 {
        ensure!(Timer::open().is_ok());
    }
    ensure!(free() + 16 * 1024 >= before);
    ensure!(open_count() == count);
    drop(timer);
    // console.device is opened as a library (no console), input.device at unit 0.
    ensure!(Console::open().is_ok() && Input::open().is_ok());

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
