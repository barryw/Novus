// Reviewed methods of the utility.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 utility.doc Autodocs.
//
// The division vectors return the quotient in D0 and the remainder in D1,
// and the 64-bit multiplies return their product in both; ndkgen gives the
// raw vectors of these a pair result (D0, D1).

impl Library {
    /// Fills `result` with the date and time `seconds` after the start of
    /// 1 January 1978 (`Amiga2Date`).
    ///
    /// ```no_run
    /// use amiga_sys::types as t;
    /// let utility = amiga_sys::Utility::open(37)?;
    /// let mut date = t::ClockData { sec: 0, min: 0, hour: 0, mday: 0, month: 0, year: 0, wday: 0 };
    /// utility.Amiga2Date(86400, &mut date);
    /// assert_eq!((date.year, date.month, date.mday), (1978, 1, 2));
    /// assert_eq!(utility.CheckDate(&date), Some(86400));
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn Amiga2Date(&self, seconds: t::ULONG, result: &mut t::ClockData) {
        // SAFETY: result is a writable ClockData; any number of seconds is a date.
        unsafe { Amiga2Date(self.as_raw(), seconds, result) };
    }

    /// The seconds from the start of 1 January 1978 to `date`, or `None` if
    /// its fields are not a legal date (`CheckDate`). `wday` is not checked.
    /// The vector itself returns zero both for an illegal date and for
    /// midnight on 1 January 1978; this method tells them apart.
    pub fn CheckDate(&self, date: &t::ClockData) -> Option<t::ULONG> {
        // SAFETY: date is a readable ClockData, which the vector validates.
        let seconds = unsafe { CheckDate(self.as_raw(), date) };
        let epoch = (date.year, date.month, date.mday, date.hour, date.min, date.sec) == (1978, 1, 1, 0, 0, 0);
        (seconds != 0 || epoch).then_some(seconds)
    }

    /// Divides `dividend` by `divisor` and returns the quotient and the
    /// remainder (`SDivMod32`). `None` for a divisor of zero, which would
    /// raise a processor exception, and for `LONG::MIN / -1`, whose quotient
    /// does not fit and for which the Autodoc defines no result.
    pub fn SDivMod32(&self, dividend: t::LONG, divisor: t::LONG) -> Option<(t::LONG, t::LONG)> {
        if divisor == 0 || (dividend == t::LONG::MIN && divisor == -1) {
            return None;
        }
        // SAFETY: the divisor is not zero and the quotient fits.
        Some(unsafe { SDivMod32(self.as_raw(), dividend, divisor) })
    }

    /// Divides `dividend` by `divisor` and returns the quotient and the
    /// remainder (`UDivMod32`). `None` for a divisor of zero, which would
    /// raise a processor exception.
    pub fn UDivMod32(&self, dividend: t::ULONG, divisor: t::ULONG) -> Option<(t::ULONG, t::ULONG)> {
        if divisor == 0 {
            return None;
        }
        // SAFETY: the divisor is not zero.
        Some(unsafe { UDivMod32(self.as_raw(), dividend, divisor) })
    }

    /// Compares two strings ignoring case (`Stricmp`): negative, zero or
    /// positive as `string1` sorts before, with or after `string2`. With
    /// locale.library installed the user's language decides, so the same
    /// strings can compare differently on another system.
    pub fn Stricmp(&self, string1: &core::ffi::CStr, string2: &core::ffi::CStr) -> t::LONG {
        // SAFETY: both strings are NUL-terminated.
        unsafe { Stricmp(self.as_raw(), string1.as_ptr().cast(), string2.as_ptr().cast()) }
    }

    /// Compares at most `length` characters of two strings ignoring case
    /// (`Strnicmp`): negative, zero or positive as `string1` sorts before,
    /// with or after `string2`. With locale.library installed the user's
    /// language decides.
    pub fn Strnicmp(&self, string1: &core::ffi::CStr, string2: &core::ffi::CStr, length: u32) -> t::LONG {
        let length = length.min(i32::MAX as u32) as t::LONG;
        // SAFETY: both strings are NUL-terminated, which ends the comparison whatever the length.
        unsafe { Strnicmp(self.as_raw(), string1.as_ptr().cast(), string2.as_ptr().cast(), length) }
    }
}

impl V39<'_> {
    /// Multiplies two signed numbers to their full 64-bit product (`SMult64`).
    pub fn SMult64(&self, arg1: t::LONG, arg2: t::LONG) -> i64 {
        // SAFETY: SMult64 takes any numbers.
        let (low, high) = unsafe { SMult64(self.as_raw(), arg1, arg2) };
        // The Autodoc writes the result "D0:D1" without saying which half is
        // which; the ROM returns the low half in D0, as `stdcheck` verifies.
        (i64::from(high) << 32) | i64::from(low as u32)
    }

    /// Multiplies two unsigned numbers to their full 64-bit product (`UMult64`).
    pub fn UMult64(&self, arg1: t::ULONG, arg2: t::ULONG) -> u64 {
        // SAFETY: UMult64 takes any numbers.
        let (low, high) = unsafe { UMult64(self.as_raw(), arg1, arg2) };
        (u64::from(high) << 32) | u64::from(low)
    }
}

impl V47<'_> {
    /// True from utility.library 47.3. The Autodoc of `VSNPrintf` says its
    /// vector offset changed in that revision, and the 64-bit divisions come
    /// after it in the vector table, so earlier V47 revisions may not have
    /// them at the offsets called here.
    fn since_47_3(&self) -> bool {
        // SAFETY: every library base starts with a Library node.
        self.version() > 47 || unsafe { (*self.as_raw().cast::<t::Library>()).lib_Revision } >= 3
    }

    /// Divides the signed 64-bit number `hi`:`lo` by `divisor` and returns
    /// the 32-bit quotient and the remainder (`SDivMod64`). `None` for a
    /// divisor of zero, which would raise a processor exception, and when
    /// the quotient does not fit in 32 bits, which the vector reports only
    /// in a processor flag. Also `None`, without calling, on utility.library
    /// 47.1 and 47.2 (`lib_Revision` below 3), whose vector table was laid
    /// out differently.
    pub fn SDivMod64(&self, hi: t::LONG, lo: t::ULONG, divisor: t::LONG) -> Option<(t::LONG, t::LONG)> {
        if !self.since_47_3() {
            return None;
        }
        let dividend = (i64::from(hi) << 32) | i64::from(lo);
        t::LONG::try_from(dividend.checked_div(i64::from(divisor))?).ok()?;
        // SAFETY: the vector is at this offset from 47.3, the divisor is not zero and the quotient fits.
        Some(unsafe { SDivMod64(self.as_raw(), hi, lo as t::LONG, divisor) })
    }

    /// Divides the unsigned 64-bit number `hi`:`lo` by `divisor` and returns
    /// the 32-bit quotient and the remainder (`UDivMod64`). `None` for a
    /// divisor of zero, which would raise a processor exception, and when
    /// the quotient does not fit in 32 bits, which the vector reports only
    /// in a processor flag. Also `None`, without calling, on utility.library
    /// 47.1 and 47.2 (`lib_Revision` below 3), whose vector table was laid
    /// out differently.
    pub fn UDivMod64(&self, hi: t::ULONG, lo: t::ULONG, divisor: t::ULONG) -> Option<(t::ULONG, t::ULONG)> {
        // The quotient fits exactly when the high half is below the divisor,
        // which also rules out a divisor of zero.
        if hi >= divisor || !self.since_47_3() {
            return None;
        }
        // SAFETY: the vector is at this offset from 47.3, the divisor is not zero and the quotient fits.
        Some(unsafe { UDivMod64(self.as_raw(), hi, lo, divisor) })
    }
}
