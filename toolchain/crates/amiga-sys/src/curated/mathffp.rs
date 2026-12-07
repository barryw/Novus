// Reviewed methods of the mathffp.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 mathffp.doc Autodocs.

impl Library {
    /// Divides `dividend` by `divisor` (`SPDiv`): the divisor comes first, as
    /// in the NDK. Both are Motorola fast floating point bit patterns.
    ///
    /// `None` when the library cannot be given `divisor`:
    /// - its low byte, sign and exponent, is zero. That is how the library
    ///   recognises zero. Before version 46 it then executes a division by
    ///   zero on purpose and the processor trap stops the program; version 46
    ///   returns the largest number for a true zero but never returns when
    ///   the mantissa is not zero too (`0x8000_0000`, the smallest positive
    ///   number, among them);
    /// - it is not normalised (bit 31, the top mantissa bit, is clear): the
    ///   library divides by the upper mantissa word, which may then be zero.
    ///
    /// Any `dividend` is accepted.
    ///
    /// ```no_run
    /// let ffp = amiga_sys::Mathffp::open(37)?;
    /// let six = ffp.SPFlt(6);
    /// assert_eq!(ffp.SPDiv(ffp.SPFlt(2), six).map(|third| ffp.SPFix(third)), Some(3));
    /// assert_eq!(ffp.SPDiv(ffp.SPFlt(0), six), None);
    /// # Ok::<(), amiga_sys::OpenError>(())
    /// ```
    pub fn SPDiv(&self, divisor: u32, dividend: u32) -> Option<u32> {
        if divisor & 0x8000_0000 == 0 || divisor & 0xff == 0 {
            return None;
        }
        // SAFETY: the divisor is normalised and its exponent byte is not zero,
        // so neither of the library's two divisions has a zero divisor.
        Some(unsafe { SPDiv(self.as_raw(), divisor, dividend) })
    }
}
