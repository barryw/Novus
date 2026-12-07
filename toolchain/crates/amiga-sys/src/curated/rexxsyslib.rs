// Reviewed methods of the rexxsyslib.library handle. Each replaces the
// method ndkgen would generate for the vector of the same name; the raw
// vector stays. Reviewed against the NDK 3.2 rexxsyslib.doc Autodocs.

/// An argument string from [`Library::CreateArgstring`], released when
/// dropped. Unlike a C string it knows its length and may hold NUL bytes.
pub struct Argstring<'a> {
    library: &'a Library,
    string: core::ptr::NonNull<t::UBYTE>,
}

impl<'a> Argstring<'a> {
    /// Wraps an argstring obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `string` must be an argstring created by ARexx, such as a result
    /// string a host received, that nothing else releases or changes.
    pub unsafe fn from_raw(library: &'a Library, string: core::ptr::NonNull<t::UBYTE>) -> Self {
        Self { library, string }
    }

    /// The string's first byte, for raw vector calls and message slots.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::UBYTE> { self.string }

    /// Gives up the argstring without releasing it, as when it is put in a
    /// message that `ClearRexxMsg` or the receiver will release.
    pub fn into_raw(self) -> core::ptr::NonNull<t::UBYTE> {
        let string = self.string;
        core::mem::forget(self);
        string
    }

    /// The string's bytes, as many as `LengthArgstring` counts.
    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: ARexx created the argstring with this length and nothing
        // changes or releases it while the guard is borrowed.
        unsafe { core::slice::from_raw_parts(self.string.as_ptr(), LengthArgstring(self.library.as_raw(), self.string.as_ptr()) as usize) }
    }
}

impl Drop for Argstring<'_> {
    fn drop(&mut self) {
        // SAFETY: ARexx created this argstring and nothing else releases it.
        unsafe { DeleteArgstring(self.library.as_raw(), self.string.as_ptr()) };
    }
}

/// The lock on the ARexx library base from [`Library::LockRexxBase`],
/// released when dropped.
pub struct BaseLock<'a> {
    library: &'a Library,
}

impl Drop for BaseLock<'_> {
    fn drop(&mut self) {
        // SAFETY: LockRexxBase(0) was called for this guard, once.
        unsafe { UnlockRexxBase(self.library.as_raw(), 0) };
    }
}

impl Library {
    /// Copies bytes into a new argument string (`CreateArgstring`). `None`
    /// when memory is short, or for more than the 65535 bytes an argstring
    /// holds. The string is released when the result is dropped.
    ///
    /// ```no_run
    /// let rexx = amiga_sys::Rexxsyslib::open(37)?;
    /// let command = rexx.CreateArgstring(b"say 'hello'").ok_or("no memory")?;
    /// assert_eq!(rexx.LengthArgstring(&command), 11);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn CreateArgstring(&self, string: &[u8]) -> Option<Argstring<'_>> {
        if string.len() > 65535 {
            return None;
        }
        // SAFETY: the bytes are readable for their length, which an argstring can hold.
        let string = core::ptr::NonNull::new(unsafe { CreateArgstring(self.as_raw(), string.as_ptr(), string.len() as t::ULONG) })?;
        Some(Argstring { library: self, string })
    }

    /// Releases an argument string (`DeleteArgstring`), as dropping it does.
    pub fn DeleteArgstring(&self, argstring: Argstring<'_>) {
        drop(argstring);
    }

    /// The length stored in an argument string (`LengthArgstring`), which
    /// counts any NUL bytes it holds.
    pub fn LengthArgstring(&self, argstring: &Argstring<'_>) -> t::ULONG {
        // SAFETY: ARexx created the argstring and the guard keeps it alive.
        unsafe { LengthArgstring(self.as_raw(), argstring.string.as_ptr()) }
    }

    /// Locks every resource of the ARexx library base (`LockRexxBase` with
    /// resource zero, the only one defined) until the result is dropped.
    ///
    /// # Safety
    /// The Autodoc calls this a semaphore lock and does not say whether it
    /// is shared or exclusive, nor that it nests. So: the task must not
    /// already hold it; it must hold it only briefly, must not wait or call
    /// anything that can wait while holding it, and must drop the guard
    /// itself, never forget it or leave it to another task. Until then every
    /// other ARexx client and ARexx itself may be blocked.
    #[must_use]
    pub unsafe fn LockRexxBase(&self) -> BaseLock<'_> {
        // SAFETY: zero is the one defined resource; the guard unlocks it
        // once, and the caller keeps the rules above.
        unsafe { LockRexxBase(self.as_raw(), 0) };
        BaseLock { library: self }
    }

    /// Releases the lock on the library base (`UnlockRexxBase`), as dropping
    /// it does.
    pub fn UnlockRexxBase(&self, lock: BaseLock<'_>) {
        drop(lock);
    }
}
