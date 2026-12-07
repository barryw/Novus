// Reviewed methods of the mathieeedoubtrans.library handle. Each replaces the
// method ndkgen would generate for the vector of the same name; the raw
// vector stays. Reviewed against the NDK 3.2 mathieeedoubtrans.doc Autodocs.

impl Library {
    /// Returns the sine of `parm`, an angle in radians, and stores its cosine
    /// in `pf2` (`IEEEDPSincos`).
    ///
    /// ```no_run
    /// let trans = amiga_sys::Mathieeedoubtrans::open(37)?;
    /// let mut cosine = 0.0;
    /// let sine = trans.IEEEDPSincos(&mut cosine, 0.5);
    /// # Ok::<(), amiga_sys::OpenError>(())
    /// ```
    pub fn IEEEDPSincos(&self, pf2: &mut t::DOUBLE, parm: t::DOUBLE) -> t::DOUBLE {
        // SAFETY: the cosine is written to eight writable bytes.
        unsafe { IEEEDPSincos(self.as_raw(), pf2, parm) }
    }
}
