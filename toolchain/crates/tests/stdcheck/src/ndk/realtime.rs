//! realtime.library: the reviewed methods of `amiga_sys::Realtime`.

use amiga_sys::realtime::{ConductorState, LockType, NewPlayer, Player};
use amiga_sys::types as t;
use amiga_sys::{Realtime, Tags};

pub fn check() -> crate::Check {
    let Ok(realtime) = Realtime::open(37) else {
        println!("skipped");
        return Ok(());
    };
    let error = |code: i32| format!("realtime error {code}");

    // SAFETY: the base is open; its open count is read, not written.
    let opens = || unsafe { (*realtime.as_raw().cast::<t::Library>()).lib_OpenCnt };
    let opened = opens();

    // A player with no conductor holds an open of the library of its own.
    let lone = realtime.CreatePlayerA(&NewPlayer::default()).map_err(error)?;
    // SAFETY: the player exists; its structure is read, not written.
    ensure!(unsafe { (*lone.as_raw().as_ptr()).pl_Source.is_null() });
    ensure!(realtime.SetConductorState(&lone, ConductorState::Running, 0) == Err(t::RTE_NOCONDUCTOR as i32));
    ensure!(!realtime.ExternalSync(&lone, 0, 100));
    ensure!(opens() == opened + 1);
    realtime.DeletePlayer(lone);
    ensure!(opens() == opened);
    // A player given up keeps that open, so the library outlives it.
    // SAFETY: the raw calls below delete the player and close its open.
    let raw = unsafe { realtime.CreatePlayerA(&NewPlayer::default()).map_err(error)?.into_raw() };
    ensure!(opens() == opened + 1);
    // SAFETY: the player was given up above and is deleted once; the open given up with it is closed in its place.
    unsafe {
        amiga_sys::realtime::DeletePlayer(realtime.as_raw(), raw.as_ptr());
        amiga_sys::exec::CloseLibrary(amiga_sys::exec_base(), realtime.as_raw().cast());
    }
    ensure!(opens() == opened);

    // A player with a conductor of its own.
    let player = realtime.CreatePlayerA(&NewPlayer { private_conductor: true, priority: -3, id: 7, ready: true, ext_sync: false }).map_err(error)?;
    // SAFETY: the player and its conductor exist while `player` does; both are read, not written.
    let (conductor, state, clock) = unsafe {
        let raw = player.as_raw().as_ptr();
        ensure!((*raw).pl_PlayerID == 7 && (*raw).pl_Link.ln_Pri == -3 && (*raw).pl_Flags & t::PLAYERF_READY as u16 != 0);
        let conductor = (*raw).pl_Source;
        ensure!(!conductor.is_null());
        (conductor, move || (&raw const (*conductor).cdt_State).read_volatile(), move || (&raw const (*conductor).cdt_ClockTime).read_volatile())
    };
    let _ = conductor;
    ensure!(u32::from(state()) == t::CONDSTATE_STOPPED);
    ensure!(!realtime.ExternalSync(&player, 0, 100));
    ensure!(realtime.SetConductorState(&player, ConductorState::Running, 0) == Ok(()));
    ensure!(u32::from(state()) == t::CONDSTATE_RUNNING);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let ticks = clock();
    println!("ndk: realtime: {ticks} ticks in 0.3 s");
    ensure!((120..1200).contains(&ticks));
    ensure!(realtime.SetConductorState(&player, ConductorState::Shuttle, 0) == Err(t::RTE_PLAYING as i32));
    ensure!(realtime.SetConductorState(&player, ConductorState::Paused, 0) == Ok(()));
    ensure!(u32::from(state()) == t::CONDSTATE_PAUSED);
    ensure!(realtime.SetConductorState(&player, ConductorState::Locate, 0) == Ok(()));
    ensure!(realtime.SetConductorState(&player, ConductorState::Stopped, 0) == Ok(()));
    ensure!(u32::from(state()) == t::CONDSTATE_STOPPED);
    ensure!(realtime.SetConductorState(&player, ConductorState::Shuttle, 0) == Ok(()));
    drop(player);

    // The external sync source of its conductor may set the time.
    let source = realtime.CreatePlayerA(&NewPlayer { private_conductor: true, ext_sync: true, ..NewPlayer::default() }).map_err(error)?;
    // SAFETY: the player exists; its flags are read.
    let granted = unsafe { (*source.as_raw().as_ptr()).pl_Flags } & t::PLAYERF_EXTSYNC as u16 != 0;
    ensure!(realtime.ExternalSync(&source, 0, 1200) == granted);
    println!("ndk: realtime: external sync granted: {granted}");
    drop(source);

    // The conductor list: a named conductor lives as long as its last player.
    let name = c"novus-ndk-check";
    // SAFETY: here and below the lock is held for one lookup, without waiting.
    let locked = || unsafe { realtime.LockRealTime(LockType::Conductors) };
    {
        let lock = locked().ok_or("LockRealTime failed")?;
        ensure!(realtime.FindConductor(&lock, name).is_none());
        // Locks nest within a task.
        let second = locked().ok_or("nested LockRealTime failed")?;
        realtime.UnlockRealTime(second);
    }
    // SAFETY: the list is terminated; the name outlives the player, which the guard deletes.
    let named = unsafe {
        let raw = amiga_sys::realtime::CreatePlayerA(realtime.as_raw(), Tags::new().tag(t::PLAYER_Conductor, name).as_ptr());
        Player::from_raw(&realtime, std::ptr::NonNull::new(raw).ok_or("CreatePlayerA with a conductor failed")?).ok_or("no memory to list the player")?
    };
    {
        let lock = locked().ok_or("LockRealTime failed")?;
        let found = realtime.FindConductor(&lock, name).ok_or("conductor not found")?;
        // SAFETY: the player exists; its conductor pointer is read.
        ensure!(found.as_ptr() == unsafe { (*named.as_raw().as_ptr()).pl_Source });
    }
    realtime.DeletePlayer(named);
    {
        let lock = locked().ok_or("LockRealTime failed")?;
        ensure!(realtime.FindConductor(&lock, name).is_none());
    }

    // Dropped players are deleted.
    // SAFETY: AvailMem takes any requirements.
    let free = || unsafe { amiga_sys::exec::AvailMem(amiga_sys::exec_base(), t::MEMF_ANY) } as i64;
    let before = free();
    for _ in 0..100 {
        ensure!(realtime.CreatePlayerA(&NewPlayer { private_conductor: true, ..NewPlayer::default() }).is_ok());
    }
    let lost = before - free();
    println!("ndk: realtime: {lost} bytes less after 100 players");
    ensure!(lost < 1024 && opens() == opened);

    // Players forgotten are deleted when the handle they came from is
    // dropped, and the open each holds is closed after it.
    let second = Realtime::open(37).map_err(|error| error.to_string())?;
    for _ in 0..3 {
        std::mem::forget(second.CreatePlayerA(&NewPlayer::default()).map_err(error)?);
    }
    let held = opens();
    drop(second);
    let after = opens();
    if held != opened + 4 || after != opened {
        return Err(format!("forgotten players: opens {opened} before, {held} held, {after} after"));
    }

    // A lock forgotten is released when the handle it came from is dropped:
    // another task waiting for the list gets it then, and not before.
    let second = Realtime::open(37).map_err(|error| error.to_string())?;
    // SAFETY: the list stays locked for half a second at most, while this
    // task waits for nothing but the check's own answer.
    let lock = unsafe { second.LockRealTime(LockType::Conductors) }.ok_or("LockRealTime failed")?;
    let raw = lock.as_raw();
    std::mem::forget(lock);
    let (got, obtained) = std::sync::mpsc::channel();
    let waiter = std::thread::spawn(move || {
        let Ok(realtime) = Realtime::open(37) else { return };
        // SAFETY: the lock is released as soon as the answer is sent.
        let lock = unsafe { realtime.LockRealTime(LockType::Conductors) };
        let _ = got.send(lock.is_some());
    });
    let early = obtained.recv_timeout(std::time::Duration::from_millis(500)).is_ok();
    drop(second);
    let late = obtained.recv_timeout(std::time::Duration::from_secs(5));
    if late.is_err() && !early {
        // Still locked by this task: unlocked here, so that the waiter ends.
        // SAFETY: this task locked the list once for the forgotten guard.
        unsafe { amiga_sys::realtime::UnlockRealTime(realtime.as_raw(), raw.as_ptr()) };
    }
    let _ = waiter.join();
    if early || late != Ok(true) {
        return Err(format!("forgotten realtime lock: taken by another task before the handle was dropped {early}, after {late:?}"));
    }
    Ok(())
}
