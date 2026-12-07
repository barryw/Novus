// Reviewed methods of the exec.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 exec.doc Autodocs.

/// Memory from [`Library::AllocVec`], freed when dropped. Its contents are
/// whatever the system left there unless `MEMF_CLEAR` was asked for, so it is
/// reached through pointers, not as a slice.
pub struct Allocation<'a> {
    exec: &'a Library,
    memory: core::ptr::NonNull<u8>,
    size: usize,
}

impl Allocation<'_> {
    /// The first byte.
    pub fn as_ptr(&self) -> *mut u8 { self.memory.as_ptr() }

    /// The size asked for, in bytes.
    pub fn len(&self) -> usize { self.size }

    /// Always false: a zero-size allocation is never made.
    pub fn is_empty(&self) -> bool { false }

    /// Gives up the memory without freeing it; free it with the raw `FreeVec`.
    pub fn into_raw(self) -> core::ptr::NonNull<u8> {
        let memory = self.memory;
        core::mem::forget(self);
        memory
    }
}

impl Drop for Allocation<'_> {
    fn drop(&mut self) {
        // SAFETY: AllocVec returned this memory and nothing else frees it.
        unsafe { FreeVec(self.exec.as_raw(), self.memory.as_ptr().cast()) };
    }
}

impl Library {
    /// Allocates memory (`AllocVec`) with `MEMF_` requirements. `None` when
    /// there is not enough, or for a size of zero.
    ///
    /// ```no_run
    /// use amiga_sys::types::{MEMF_CHIP, MEMF_CLEAR};
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let plane = exec.AllocVec(320 / 8 * 200, MEMF_CHIP | MEMF_CLEAR).ok_or("no chip memory")?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AllocVec(&self, size: t::ULONG, requirements: t::ULONG) -> Option<Allocation<'_>> {
        if size == 0 {
            return None;
        }
        // SAFETY: AllocVec accepts any size and requirements.
        let memory = core::ptr::NonNull::new(unsafe { AllocVec(self.as_raw(), size, requirements) })?;
        Some(Allocation { exec: self, memory: memory.cast(), size: size as usize })
    }

    /// Frees memory (`FreeVec`), as dropping it does.
    pub fn FreeVec(&self, allocation: Allocation<'_>) {
        drop(allocation);
    }

    /// Finds a task by name, or the calling task for `None` (`FindTask`).
    /// A task found by name can end at any time: use the result under
    /// `Forbid`.
    pub fn FindTask<'a>(&self, name: impl Into<Option<&'a core::ffi::CStr>>) -> Option<core::ptr::NonNull<t::Task>> {
        let name = name.into().map_or(core::ptr::null(), |name| name.as_ptr().cast());
        // SAFETY: the name is NUL-terminated or NULL.
        core::ptr::NonNull::new(unsafe { FindTask(self.as_raw(), name) })
    }

    /// Waits until one of the signals in `signals` arrives and returns those
    /// that did (`Wait`). With no signals it would never return, so it
    /// returns zero at once.
    pub fn Wait(&self, signals: t::ULONG) -> t::ULONG {
        if signals == 0 {
            return 0;
        }
        // SAFETY: Wait takes any signal mask.
        unsafe { Wait(self.as_raw(), signals) }
    }

    /// Sets the calling task's signals selected by `mask` to `new` and
    /// returns the previous state (`SetSignal`). `SetSignal(0, 0)` reads them.
    pub fn SetSignal(&self, new: t::ULONG, mask: t::ULONG) -> t::ULONG {
        // SAFETY: SetSignal takes any values and only changes the caller's signals.
        unsafe { SetSignal(self.as_raw(), new, mask) }
    }
}
