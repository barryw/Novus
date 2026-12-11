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

/// A lock on a realtime.library list, released when dropped, or when the
/// program ends if it is forgotten (see [`crate::exit`]).
pub struct RealTimeLock<'a> {
    realtime: core::marker::PhantomData<&'a Library>,
    lock: core::ptr::NonNull<core::ffi::c_void>,
    held: crate::exit::Tracked<HeldLock>,
}

/// A list lock to release, listed by [`crate::exit`].
struct HeldLock {
    realtime: Base,
    lock: *mut core::ffi::c_void,
}

impl Drop for HeldLock {
    fn drop(&mut self) {
        // SAFETY: LockRealTime returned this handle and nothing else unlocks
        // it. At exit the task that locked the list may be gone; unlocking it
        // from this one is the only way any task uses realtime.library again.
        unsafe { UnlockRealTime(self.realtime, self.lock) };
    }
}

impl<'a> RealTimeLock<'a> {
    /// Takes over a lock obtained elsewhere. With no memory to list it, the
    /// list is unlocked and the result is `None`.
    ///
    /// # Safety
    /// `lock` must be a result of the raw `LockRealTime`, made by the calling
    /// task, that nothing else unlocks.
    pub unsafe fn from_raw(realtime: &'a Library, lock: core::ptr::NonNull<core::ffi::c_void>) -> Option<Self> {
        let state = HeldLock { realtime: realtime.as_raw(), lock: lock.as_ptr() };
        // SAFETY: the value borrows `realtime`; an unlisted state unlocks the list when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, realtime.parent()) }.ok()?;
        Some(Self { realtime: core::marker::PhantomData, lock, held })
    }

    /// The lock handle, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<core::ffi::c_void> { self.lock }

    /// Gives up the lock without releasing it.
    ///
    /// # Safety
    /// Something must unlock the list: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<core::ffi::c_void> {
        let this = core::mem::ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so its state is moved out once.
        core::mem::forget(unsafe { core::ptr::read(&this.held) }.into_inner());
        this.lock
    }
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and unlock the list under it.
impl Drop for RealTimeLock<'_> {
    fn drop(&mut self) {}
}

/// A player, deleted when dropped, or when the program ends if it is
/// forgotten (see [`crate::exit`]).
pub struct Player<'a> {
    realtime: core::marker::PhantomData<&'a Library>,
    player: core::ptr::NonNull<t::Player>,
    held: crate::exit::Tracked<HeldPlayer>,
}

/// A player to delete, listed by [`crate::exit`].
struct HeldPlayer {
    realtime: Base,
    player: *mut t::Player,
    /// An open of the library of this value's own, or NULL: the library's
    /// timer interrupt runs the player until it is deleted, so the library
    /// must stay open until then, also when the handle the player was made
    /// from is not the one that opened it.
    pin: *mut t::Library,
}

impl Drop for HeldPlayer {
    fn drop(&mut self) {
        // SAFETY: CreatePlayerA returned this player and nothing else
        // deletes it; the open is this value's own or NULL, which
        // CloseLibrary accepts, and is closed once, after the player is gone.
        unsafe {
            DeletePlayer(self.realtime, self.player);
            crate::exec::CloseLibrary(crate::exec_base(), self.pin);
        }
    }
}

impl<'a> Player<'a> {
    /// Takes over a player obtained elsewhere. With no memory to list it,
    /// the player is deleted and the result is `None`.
    ///
    /// # Safety
    /// `player` must be a result of the raw `CreatePlayerA` that nothing else
    /// deletes, and whatever its hook, name and alarm task refer to must stay
    /// valid while this value lives. realtime.library must stay open until
    /// the player is deleted.
    pub unsafe fn from_raw(realtime: &'a Library, player: core::ptr::NonNull<t::Player>) -> Option<Self> {
        // SAFETY: as the caller promises.
        unsafe { Self::own(realtime, player, core::ptr::null_mut()) }
    }

    /// Lists a player with the open of the library it holds, or NULL. With
    /// no memory for that, deletes the player and closes the open.
    ///
    /// # Safety
    /// As for [`Player::from_raw`]; `pin` is an open of realtime.library
    /// that nothing else closes, or NULL.
    unsafe fn own(realtime: &'a Library, player: core::ptr::NonNull<t::Player>, pin: *mut t::Library) -> Option<Self> {
        let state = HeldPlayer { realtime: realtime.as_raw(), player: player.as_ptr(), pin };
        // SAFETY: the value borrows `realtime`; an unlisted state deletes the player when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, realtime.parent()) }.ok()?;
        Some(Self { realtime: core::marker::PhantomData, player, held })
    }

    /// The player, for raw vector calls. The structure is read-only.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::Player> { self.player }

    /// Gives up the player without deleting it. The open of the library
    /// that [`Library::CreatePlayerA`] gave this value is given up with it,
    /// so the library stays open under the player.
    ///
    /// # Safety
    /// Something must delete the player: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::Player> {
        let this = core::mem::ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so its state is moved out once.
        core::mem::forget(unsafe { core::ptr::read(&this.held) }.into_inner());
        this.player
    }
}

// As for `RealTimeLock`: the impl keeps what this value borrows alive until it is dropped.
impl Drop for Player<'_> {
    fn drop(&mut self) {}
}

impl Library {
    /// Locks one of the library's lists against changes by other tasks
    /// (`LockRealTime`), waiting until it is free. The list is unlocked when
    /// the result is dropped, or when the program ends if it is forgotten.
    /// `None`, without waiting, when there is no memory to list the result.
    ///
    /// # Safety
    /// Every other task that calls `LockRealTime`, creates or deletes a
    /// player or otherwise changes the list waits for as long as the lock
    /// is held. The caller must unlock promptly: it must not wait for
    /// anything while it holds the lock (no `Wait`, no DOS or other I/O, no
    /// requester), and must not forget the result.
    pub unsafe fn LockRealTime(&self, lockType: LockType) -> Option<RealTimeLock<'_>> {
        // The memory is taken first, so that a lock obtained is always listed.
        let node = crate::exit::Reserved::new()?;
        // SAFETY: the lock type is one the library defines; the caller keeps the hold short.
        let lock = core::ptr::NonNull::new(unsafe { LockRealTime(self.as_raw(), lockType as t::ULONG) })?;
        // SAFETY: the value borrows this handle; the listed state unlocks the list once.
        let held = unsafe { node.list(HeldLock { realtime: self.as_raw(), lock: lock.as_ptr() }, self.parent()) };
        Some(RealTimeLock { realtime: core::marker::PhantomData, lock, held })
    }

    /// Unlocks a list (`UnlockRealTime`), as dropping the lock does.
    pub fn UnlockRealTime(&self, lock: RealTimeLock<'_>) {
        drop(lock);
    }

    /// Creates a player (`CreatePlayerA`). `Err` carries the library's error
    /// code, `RTE_NOMEMORY` or `RTE_NOTIMER`, or zero if it gave none;
    /// `RTE_NOMEMORY` also, with the player deleted, when there is no memory
    /// to list the result. The player is deleted when the result is dropped,
    /// or when the program ends if it is forgotten. The result holds an open
    /// of the library of its own, so that the player never outlives the
    /// library, whichever handle it was made from.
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
            // SAFETY: the library made the player for this call, with no
            // pointers, and the pin is this call's own open.
            Some(player) => unsafe { Player::own(self, player, pin) }.ok_or(t::RTE_NOMEMORY as t::LONG),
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
