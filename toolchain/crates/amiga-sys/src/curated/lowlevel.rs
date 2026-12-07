// Reviewed methods of the lowlevel.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 lowlevel.doc Autodocs.

impl Library {
    /// The device on a joystick or mouse port and its state (`ReadJoyPort`):
    /// compare the result masked with `JP_TYPE_MASK` to the `JP_TYPE_`
    /// values, then test the `JPF_` bits. Ports are 0 to 3; any other number
    /// gives `JP_TYPE_NOTAVAIL` without calling the library, as does a port
    /// another task is reading. The first call for a port makes the library
    /// claim the port's hardware, which it keeps.
    ///
    /// ```no_run
    /// use amiga_sys::types::{JPF_BUTTON_RED, JP_TYPE_JOYSTK, JP_TYPE_MASK};
    /// let lowlevel = amiga_sys::Lowlevel::open(40)?;
    /// let state = lowlevel.ReadJoyPort(1);
    /// let fire = state & JP_TYPE_MASK == JP_TYPE_JOYSTK && state & JPF_BUTTON_RED != 0;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn ReadJoyPort(&self, port: t::ULONG) -> t::ULONG {
        if port > 3 {
            return t::JP_TYPE_NOTAVAIL;
        }
        // SAFETY: the port is in range and the caller is a task, not an interrupt.
        unsafe { ReadJoyPort(self.as_raw(), port) }
    }

    /// Fills in `kq_Pressed` for the rawkey code in `kq_KeyCode` of each
    /// entry (`QueryKeys`). The keys are read whichever window has the input
    /// focus.
    pub fn QueryKeys(&self, queryArray: &mut [t::KeyQuery]) {
        // The Autodoc declares the count a UBYTE and the SFD a LONG: at most
        // 255 entries a call are right for both.
        for chunk in queryArray.chunks_mut(255) {
            // SAFETY: the chunk is writable for `chunk.len()` entries.
            unsafe { QueryKeys(self.as_raw(), chunk.as_mut_ptr(), chunk.len() as t::LONG) };
        }
    }

    /// The time since the last call with the same `context`
    /// (`ElapsedTime`), as seconds in the high 16 bits and a fraction in the
    /// low 16, at most about 16 hours. The first call with a context returns
    /// a meaningless value: start with a zeroed one and ignore that result.
    pub fn ElapsedTime(&self, context: &mut t::EClockVal) -> t::ULONG {
        // SAFETY: the context is two writable longwords of any value.
        unsafe { ElapsedTime(self.as_raw(), context) }
    }
}
