//! What `std` holds of the OS is given back however the program ends.
//!
//! An owner of a DOS handle or lock, a parked socket or a segment lists it in
//! a [`Held`] kept in the owner's own heap state, made before the resource,
//! so listing never allocates and cannot fail. Dropping the owner unlists the
//! resource and releases it, as it always did. A program can also end without
//! dropping it: a panic, `process::exit` on any thread, a failed allocation,
//! Ctrl-C or a CPU exception. Each of these ends on the main task in the
//! startup code's exit path, whose cleanup handler calls [`release_all`] once
//! the program's threads and child processes have stopped and before the heap
//! the nodes live in is freed. It releases what is still listed, whichever
//! task listed it.

use crate::io;
use crate::ptr::null_mut;
use crate::sys::pal::syscall as sys;

/// One resource listed until its owner gives it back.
pub(crate) struct Held {
    newer: *mut Held,
    older: *mut Held,
    /// Gives the resource back; `Some` while listed.
    release: Option<unsafe fn(u32)>,
    value: u32,
}

// SAFETY: the links are only changed under Forbid, through `&mut self` or
// by `release_all` once no other thread runs.
unsafe impl Send for Held {}
// SAFETY: as above; `&self` reads only `value`.
unsafe impl Sync for Held {}

/// The resource listed last. Changed only under Forbid.
static mut NEWEST: *mut Held = null_mut();

impl Held {
    pub(crate) const fn new() -> Held {
        Held { newer: null_mut(), older: null_mut(), release: None, value: 0 }
    }

    /// The value listed last.
    pub(crate) fn value(&self) -> u32 {
        self.value
    }

    /// Lists `value`, which `release` gives back if the program ends first.
    ///
    /// # Safety
    /// `self` must not be listed, and must stay where it is, in memory that
    /// lasts until the heap is freed, until it is unlisted.
    pub(crate) unsafe fn list(&mut self, value: u32, release: unsafe fn(u32)) {
        let this: *mut Held = self;
        self.value = value;
        // SAFETY: the list changes only under Forbid.
        unsafe {
            sys::forbid();
            self.release = Some(release);
            self.newer = null_mut();
            self.older = NEWEST;
            if !NEWEST.is_null() {
                (*NEWEST).newer = this;
            }
            NEWEST = this;
            sys::permit();
        }
    }

    /// Unlists the resource, which its owner hands on, and returns what
    /// would have released it. `None` if it was not listed: never, or
    /// released by the program's end.
    pub(crate) fn take(&mut self) -> Option<unsafe fn(u32)> {
        // SAFETY: the list changes only under Forbid.
        unsafe {
            sys::forbid();
            let release = self.release.take();
            if release.is_some() {
                unlink(self);
            }
            sys::permit();
            release
        }
    }

    /// Unlists the resource and gives it back, as its owner's drop does.
    pub(crate) fn release(&mut self) {
        if let Some(release) = self.take() {
            // SAFETY: the resource was listed with this function, and taking
            // it off the list made this its only release.
            unsafe { release(self.value) };
        }
    }
}

/// Takes `held`, which is listed, off the list. Called under Forbid.
unsafe fn unlink(held: *mut Held) {
    // SAFETY: as the caller promises; listed neighbours are live.
    unsafe {
        let (newer, older) = ((*held).newer, (*held).older);
        if newer.is_null() {
            NEWEST = older;
        } else {
            (*newer).older = older;
        }
        if !older.is_null() {
            (*older).newer = newer;
        }
    }
}

/// Gives back everything still listed, the newest first. Each is unlisted
/// before it is released, so one that faults is not tried again when the
/// program ends a second time.
///
/// # Safety
/// Called by the exit handler, once no other thread of the program runs.
pub(crate) unsafe fn release_all() {
    loop {
        // SAFETY: the list changes only under Forbid.
        let (release, value) = unsafe {
            sys::forbid();
            let held = NEWEST;
            // A listed node always has its release.
            let taken = held.as_mut().and_then(|held| held.release.take().map(|release| (release, held.value)));
            if !held.is_null() {
                unlink(held);
            }
            sys::permit();
            match taken {
                Some(taken) => taken,
                None => return,
            }
        };
        // SAFETY: the resource was listed with this function and is unlisted now.
        unsafe { release(value) };
    }
}

/// `value`, or the OS error when it is zero.
pub(crate) fn acquired(value: u32) -> io::Result<u32> {
    if value != 0 { Ok(value) } else { Err(io::Error::last_os_error()) }
}

/// Releases a DOS lock.
pub(crate) unsafe fn unlock(lock: u32) {
    // SAFETY: as the caller promises, the lock is held and released once.
    unsafe { sys::unlock(lock) };
}

/// Closes a DOS file handle.
pub(crate) unsafe fn close(file: u32) {
    // SAFETY: as the caller promises, the handle is open and closed once.
    unsafe { sys::close(file) };
}

/// Unloads a segment list from `LoadSeg`.
pub(crate) unsafe fn unload_seg(segment: u32) {
    // SAFETY: as the caller promises, the segments are loaded and unused.
    unsafe { sys::unload_seg(segment) };
}

/// A DOS lock, unlocked when dropped or, failing that, when the program ends.
pub(crate) struct Lock(Box<Held>);

impl Lock {
    /// Takes a lock with `lock`, listed in a node made before it.
    pub(crate) fn new(lock: impl FnOnce() -> io::Result<u32>) -> io::Result<Lock> {
        let mut held = Box::new(Held::new());
        // SAFETY: the node is boxed, so it stays where it is until dropped.
        unsafe { held.list(lock()?, unlock) };
        Ok(Lock(held))
    }

    pub(crate) fn raw(&self) -> u32 {
        self.0.value()
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        self.0.release();
    }
}
