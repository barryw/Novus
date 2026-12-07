// Reviewed methods of the mathieeesingtrans.library handle. Each replaces the
// method ndkgen would generate for the vector of the same name; the raw
// vector stays. Reviewed against the NDK 3.2 mathieeesingtrans.doc Autodocs.

impl Library {
    /// Returns the sine of `parm`, an angle in radians, and stores its cosine
    /// in `cosptr` (`IEEESPSincos`).
    ///
    /// ```no_run
    /// let trans = amiga_sys::Mathieeesingtrans::open(37)?;
    /// let mut cosine = 0.0;
    /// let sine = trans.IEEESPSincos(&mut cosine, 0.5);
    /// # Ok::<(), amiga_sys::OpenError>(())
    /// ```
    pub fn IEEESPSincos(&self, cosptr: &mut t::FLOAT, parm: t::FLOAT) -> t::FLOAT {
        // SAFETY: the cosine is written to four writable bytes.
        unsafe { IEEESPSincos(self.as_raw(), cosptr, parm) }
    }
}
