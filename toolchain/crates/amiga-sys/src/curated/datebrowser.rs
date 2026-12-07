// Reviewed methods of the datebrowser.gadget handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 datebrowser_gc.doc Autodocs.

impl Library {
    /// The day of the week of a date, 0 for Sunday to 6 for Saturday
    /// (`JulianWeekDay`). `None` when `day` is not 1 to 31 or `month` not 1 to
    /// 12, the ranges the Autodoc gives; the vector is not called then.
    pub fn JulianWeekDay(&self, day: t::ULONG, month: t::ULONG, year: t::LONG) -> Option<t::UWORD> {
        if !(1..=31).contains(&day) || !(1..=12).contains(&month) {
            return None;
        }
        // SAFETY: day and month are in the documented ranges; any year is taken.
        Some(unsafe { JulianWeekDay(self.as_raw(), day, month, year) })
    }

    /// The number of days of a month of a year (`JulianMonthDays`). `None`
    /// when `month` is not 1 to 12; the vector is not called then.
    pub fn JulianMonthDays(&self, month: t::ULONG, year: t::LONG) -> Option<t::UWORD> {
        if !(1..=12).contains(&month) {
            return None;
        }
        // SAFETY: the month is one of the twelve; any year is taken.
        Some(unsafe { JulianMonthDays(self.as_raw(), month, year) })
    }
}
