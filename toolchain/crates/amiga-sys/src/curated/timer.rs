// Reviewed methods of the timer.device handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 timer.doc Autodocs.
//
// `Library::open` opens the device with a `timerequest` of its own and closes
// it when dropped; `Library::from_raw` wraps the `io_Device` of a request
// opened elsewhere.

/// True when the microseconds are "normalized" as the device requires:
/// below one million.
fn normalized(time: &t::timeval) -> bool { time.tv_micro < 1_000_000 }

impl Library {
    /// Adds `src` to `dest` (`AddTime`). Returns false, leaving `dest` as it
    /// was, when the microseconds of either are not below one million.
    ///
    /// ```no_run
    /// use amiga_sys::types as t;
    /// fn later(timer: &amiga_sys::Timer, seconds: u32) -> t::timeval {
    ///     let mut time = t::timeval { tv_secs: 0, tv_micro: 0 };
    ///     timer.GetSysTime(&mut time);
    ///     timer.AddTime(&mut time, &t::timeval { tv_secs: seconds, tv_micro: 0 });
    ///     time
    /// }
    /// ```
    pub fn AddTime(&self, dest: &mut t::timeval, src: &t::timeval) -> bool {
        if !normalized(dest) || !normalized(src) {
            return false;
        }
        // SAFETY: both point to timevals with normalized microseconds; dest is writable.
        unsafe { AddTime(self.as_raw(), dest, src) };
        true
    }

    /// Subtracts `src` from `dest` (`SubTime`). Returns false, leaving `dest`
    /// as it was, when the microseconds of either are not below one million.
    /// The Autodoc does not say what `dest` holds when `src` is the later
    /// time: compare with [`Library::CmpTime`] first.
    pub fn SubTime(&self, dest: &mut t::timeval, src: &t::timeval) -> bool {
        if !normalized(dest) || !normalized(src) {
            return false;
        }
        // SAFETY: both point to timevals with normalized microseconds; dest is writable.
        unsafe { SubTime(self.as_raw(), dest, src) };
        true
    }

    /// Compares two times (`CmpTime`): `Greater` when `dest` is the later
    /// one. The vector's own result has the opposite sign, -1 for a later
    /// `dest`. `None` when the microseconds of either are not below one
    /// million.
    pub fn CmpTime(&self, dest: &t::timeval, src: &t::timeval) -> Option<core::cmp::Ordering> {
        if !normalized(dest) || !normalized(src) {
            return None;
        }
        // SAFETY: both point to readable timevals with normalized microseconds.
        Some(0.cmp(&unsafe { CmpTime(self.as_raw(), dest, src) }))
    }

    /// Stores the current 64-bit E-Clock count in `dest` and returns the
    /// E-Clock's rate in ticks per second (`ReadEClock`).
    pub fn ReadEClock(&self, dest: &mut t::EClockVal) -> t::ULONG {
        // SAFETY: dest is a writable EClockVal.
        unsafe { ReadEClock(self.as_raw(), dest) }
    }

    /// Stores the system time in `dest` (`GetSysTime`). It starts at zero at
    /// power on, unless set with the device's `TR_SETSYSTIME` command, and
    /// never repeats or runs backwards unless set back.
    pub fn GetSysTime(&self, dest: &mut t::timeval) {
        // SAFETY: dest is a writable timeval.
        unsafe { GetSysTime(self.as_raw(), dest) };
    }
}
