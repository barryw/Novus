// Reviewed methods of the realtime.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 realtime.doc Autodocs and libraries/realtime.h.

/// Which internal list [`Library::LockRealTime`] locks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum LockType {
    /// `RT_CONDUCTORS`: the conductor list.
    Conductors = t::RT_CONDUCTORS,
}

/// A play state for [`Library::SetConductorState`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum ConductorState {
    /// `CONDSTATE_STOPPED`: the clock is stopped.
    Stopped = t::CONDSTATE_STOPPED as i32,
    /// `CONDSTATE_PAUSED`: the clock is paused; running again keeps its time.
    Paused = t::CONDSTATE_PAUSED as i32,
    /// `CONDSTATE_LOCATE`: run once every player is ready.
    Locate = t::CONDSTATE_LOCATE as i32,
    /// `CONDSTATE_RUNNING`: run now.
    Running = t::CONDSTATE_RUNNING as i32,
    /// `CONDSTATE_SHUTTLE`: the time is changing but the clock is not running.
    Shuttle = t::CONDSTATE_SHUTTLE,
}

/// The attributes [`Library::CreatePlayerA`] gives a new player: those whose
/// tags carry plain values. A player with a name, a hook, an alarm or a
/// shared conductor is made with the raw vector.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct NewPlayer {
    /// Link the player to a conductor of its own (`PLAYER_Conductor` of ~0);
    /// otherwise it has no conductor.
    pub private_conductor: bool,
    /// `PLAYER_Priority`.
    pub priority: i8,
    /// `PLAYER_ID`, for the application's use.
    pub id: u16,
    /// `PLAYER_Ready`: the ready flag.
    pub ready: bool,
    /// `PLAYER_ExtSync`: try to become the conductor's external sync source.
    pub ext_sync: bool,
}

/// A lock on a realtime.library list, released when dropped.
pub struct RealTimeLock<'a> {
    realtime: &'a Library,
    lock: core::ptr::NonNull<core::ffi::c_void>,
}

impl<'a> RealTimeLock<'a> {
    /// Wraps a lock obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `lock` must be a result of the raw `LockRealTime`, made by the calling
    /// task, that nothing else unlocks.
    pub unsafe fn from_raw(realtime: &'a Library, lock: core::ptr::NonNull<core::ffi::c_void>) -> Self { Self { realtime, lock } }

    /// The lock handle, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<core::ffi::c_void> { self.lock }

    /// Gives up the lock without releasing it.
    pub fn into_raw(self) -> core::ptr::NonNull<core::ffi::c_void> {
        let lock = self.lock;
        core::mem::forget(self);
        lock
    }
}

impl Drop for RealTimeLock<'_> {
    fn drop(&mut self) {
        // SAFETY: LockRealTime returned this handle to this task and nothing else unlocks it.
        unsafe { UnlockRealTime(self.realtime.as_raw(), self.lock.as_ptr()) };
    }
}

/// A player, deleted when dropped.
pub struct Player<'a> {
    realtime: &'a Library,
    player: core::ptr::NonNull<t::Player>,
    /// An open of the library of this value's own, or NULL: the library's
    /// timer interrupt runs a player that was forgotten, so the library
    /// must then stay open.
    pin: *mut t::Library,
}

impl<'a> Player<'a> {
    /// Wraps a player obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `player` must be a result of the raw `CreatePlayerA` that nothing else
    /// deletes, and whatever its hook, name and alarm task refer to must stay
    /// valid while this value lives. realtime.library must stay open until
    /// the player is deleted, also if this value is forgotten.
    pub unsafe fn from_raw(realtime: &'a Library, player: core::ptr::NonNull<t::Player>) -> Self { Self { realtime, player, pin: core::ptr::null_mut() } }

    /// The player, for raw vector calls. The structure is read-only.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::Player> { self.player }

    /// Gives up the player without deleting it. The open of the library
    /// that [`Library::CreatePlayerA`] gave this value is given up with it,
    /// so the library stays open under the player.
    pub fn into_raw(self) -> core::ptr::NonNull<t::Player> {
        let player = self.player;
        core::mem::forget(self);
        player
    }
}

impl Drop for Player<'_> {
    fn drop(&mut self) {
        // SAFETY: CreatePlayerA returned this player and nothing else
        // deletes it; the open is this value's own or NULL, which
        // CloseLibrary accepts, and is closed once, after the player is gone.
        unsafe {
            DeletePlayer(self.realtime.as_raw(), self.player.as_ptr());
            crate::exec::CloseLibrary(crate::exec_base(), self.pin);
        }
    }
}

impl Library {
    /// Locks one of the library's lists against changes by other tasks
    /// (`LockRealTime`), waiting until it is free. The list is unlocked when
    /// the result is dropped.
    ///
    /// # Safety
    /// Every other task that calls `LockRealTime`, creates or deletes a
    /// player or otherwise changes the list waits for as long as the lock
    /// is held. The caller must unlock promptly: it must not wait for
    /// anything while it holds the lock (no `Wait`, no DOS or other I/O, no
    /// requester), and must not forget the result.
    pub unsafe fn LockRealTime(&self, lockType: LockType) -> Option<RealTimeLock<'_>> {
        // SAFETY: the lock type is one the library defines; the caller keeps the hold short.
        let lock = core::ptr::NonNull::new(unsafe { LockRealTime(self.as_raw(), lockType as t::ULONG) })?;
        Some(RealTimeLock { realtime: self, lock })
    }

    /// Unlocks a list (`UnlockRealTime`), as dropping the lock does.
    pub fn UnlockRealTime(&self, lock: RealTimeLock<'_>) {
        drop(lock);
    }

    /// Creates a player (`CreatePlayerA`). `Err` carries the library's error
    /// code, `RTE_NOMEMORY` or `RTE_NOTIMER`, or zero if it gave none. The
    /// player is deleted when the result is dropped. The result holds an
    /// open of the library of its own, so that a player whose guard is
    /// forgotten never outlives the library.
    ///
    /// ```no_run
    /// use amiga_sys::realtime::{ConductorState, NewPlayer};
    /// let realtime = amiga_sys::Realtime::open(37)?;
    /// let options = NewPlayer { private_conductor: true, ready: true, ..NewPlayer::default() };
    /// let player = realtime.CreatePlayerA(&options).map_err(|code| format!("realtime error {code}"))?;
    /// let started = realtime.SetConductorState(&player, ConductorState::Running, 0);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn CreatePlayerA(&self, tagList: &NewPlayer) -> Result<Player<'_>, t::LONG> {
        let mut error: t::LONG = 0;
        let mut tags = crate::Tags::new().tag(t::PLAYER_ErrorCode, &raw mut error);
        if tagList.private_conductor {
            tags = tags.tag(t::PLAYER_Conductor, !0u32);
        }
        if tagList.priority != 0 {
            tags = tags.tag(t::PLAYER_Priority, tagList.priority);
        }
        if tagList.id != 0 {
            tags = tags.tag(t::PLAYER_ID, tagList.id);
        }
        if tagList.ready {
            tags = tags.tag(t::PLAYER_Ready, true);
        }
        if tagList.ext_sync {
            tags = tags.tag(t::PLAYER_ExtSync, true);
        }
        // SAFETY: ExecBase is valid and NAME is NUL-terminated.
        let pin = unsafe { crate::exec::OpenLibrary(crate::exec_base(), NAME.as_ptr().cast(), 0) };
        if pin.is_null() {
            return Err(0);
        }
        // SAFETY: the list is terminated; its only pointer is to `error`,
        // which the library writes during the call.
        let player = unsafe { CreatePlayerA(self.as_raw(), tags.as_ptr()) };
        match core::ptr::NonNull::new(player) {
            Some(player) => Ok(Player { realtime: self, player, pin }),
            None => {
                // SAFETY: the open above, closed once.
                unsafe { crate::exec::CloseLibrary(crate::exec_base(), pin) };
                Err(error)
            }
        }
    }

    /// Deletes a player (`DeletePlayer`), as dropping it does. Its conductor
    /// goes with its last player.
    pub fn DeletePlayer(&self, player: Player<'_>) {
        drop(player);
    }

    /// Changes the play state of the player's conductor
    /// (`SetConductorState`). `time` is the start time offset in ticks of
    /// 1/1200 second. `Err` carries the library's error code, such as
    /// `RTE_NOCONDUCTOR` or `RTE_PLAYING`.
    pub fn SetConductorState(&self, player: &Player<'_>, state: ConductorState, time: t::LONG) -> Result<(), t::LONG> {
        // SAFETY: the player exists and the state is one the library defines.
        let error = unsafe { SetConductorState(self.as_raw(), player.player.as_ptr(), state as i32 as t::ULONG, time) };
        if error == 0 { Ok(()) } else { Err(error) }
    }

    /// Constrains the time of the player's conductor to `minTime..=maxTime`
    /// (`ExternalSync`); time never runs backwards. False if the player is
    /// not the conductor's external sync source or has no conductor.
    pub fn ExternalSync(&self, player: &Player<'_>, minTime: t::LONG, maxTime: t::LONG) -> bool {
        // SAFETY: the player exists.
        unsafe { ExternalSync(self.as_raw(), player.player.as_ptr(), minTime, maxTime) != 0 }
    }

    /// Finds a conductor by name (`FindConductor`) while the conductor list
    /// is locked. The conductor is read-only and can go away once the lock
    /// is released or its last player is deleted.
    pub fn FindConductor(&self, lock: &RealTimeLock<'_>, name: &core::ffi::CStr) -> Option<core::ptr::NonNull<t::Conductor>> {
        let _ = lock;
        // SAFETY: the conductor list is locked and the name is NUL-terminated.
        core::ptr::NonNull::new(unsafe { FindConductor(self.as_raw(), name.as_ptr().cast()) })
    }
}
