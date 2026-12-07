//! battclock.resource: the battery-backed clock, where the machine has one.

use amiga_sys::Battclock;

pub fn check() -> crate::Check {
    let Ok(clock) = Battclock::open() else {
        println!("ndk: battclock skipped");
        return Ok(());
    };
    let before = clock.ReadBattClock();
    // SAFETY (every write and reset below): this is a test machine whose
    // clock nothing else uses during the check; the time read first is put
    // back before returning.
    // The clock runs on, and writing the time it shows changes nothing.
    unsafe { clock.WriteBattClock(before) };
    let after = clock.ReadBattClock();
    ensure!(after >= before && after - before < 10);
    // A reset is followed by the time again, here the one read before.
    unsafe { clock.ResetBattClock() };
    let reset = clock.ReadBattClock();
    unsafe { clock.WriteBattClock(after) };
    let restored = clock.ReadBattClock();
    println!("ndk: battclock {before} reset {reset} restored {restored}");
    ensure!(restored >= after && restored - after < 10);
    // Any time is taken; the one read first is put back.
    unsafe { clock.WriteBattClock(u32::MAX) };
    unsafe { clock.WriteBattClock(0) };
    unsafe { clock.WriteBattClock(restored) };
    let last = clock.ReadBattClock();
    ensure!(last >= restored && last - restored < 10);
    Ok(())
}
