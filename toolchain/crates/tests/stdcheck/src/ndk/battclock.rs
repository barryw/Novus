//! battclock.resource: the battery-backed clock, where the machine has one.

use amiga_sys::{Battclock, Exec};

pub fn check() -> crate::Check {
    let exec = Exec::open(37).map_err(|error| error.to_string())?;
    // SAFETY: the name is NUL-terminated; a resource is never closed.
    let Some(base) = (unsafe { exec.OpenResource(c"battclock.resource") }) else {
        println!("ndk: battclock skipped");
        return Ok(());
    };
    // SAFETY: OpenResource returned the base of battclock.resource, which stays.
    let clock = unsafe { Battclock::from_raw(base.as_ptr().cast()) };
    let before = clock.ReadBattClock();
    // The clock runs on, and writing the time it shows changes nothing.
    clock.WriteBattClock(before);
    let after = clock.ReadBattClock();
    ensure!(after >= before && after - before < 10);
    // A reset is followed by the time again, here the one read before.
    clock.ResetBattClock();
    let reset = clock.ReadBattClock();
    clock.WriteBattClock(after);
    let restored = clock.ReadBattClock();
    println!("ndk: battclock {before} reset {reset} restored {restored}");
    ensure!(restored >= after && restored - after < 10);
    // Any time is taken; the one read first is put back.
    clock.WriteBattClock(u32::MAX);
    clock.WriteBattClock(0);
    clock.WriteBattClock(restored);
    let last = clock.ReadBattClock();
    ensure!(last >= restored && last - restored < 10);
    Ok(())
}
