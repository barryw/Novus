// Reviewed methods of the commodities.library handle. Each replaces the
// method ndkgen would generate for the vector of the same name; the raw
// vector stays. Reviewed against the NDK 3.2 commodities.doc Autodocs.

impl Library {
    /// Fills an input expression from a description such as
    /// `"ctrl alt f1"` (`ParseIX`). The error is the vector's result: -1
    /// when the description has tokens after its end. `ix_Version` is left
    /// as it was: set it to `IX_VERSION` before giving the expression to
    /// `SetFilterIX` or `MatchIX`.
    ///
    /// ```no_run
    /// use amiga_sys::types as t;
    /// let commodities = amiga_sys::Commodities::open(37)?;
    /// let mut ix = t::IX { ix_Version: t::IX_VERSION as u8, ix_Class: 0, ix_Code: 0, ix_CodeMask: 0, ix_Qualifier: 0, ix_QualMask: 0, ix_QualSame: 0 };
    /// let parsed = commodities.ParseIX(c"ctrl alt f1", &mut ix).is_ok();
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn ParseIX(&self, description: &core::ffi::CStr, ix: &mut t::IX) -> Result<(), t::LONG> {
        // SAFETY: the description is NUL-terminated and the expression,
        // which holds no pointers, is writable.
        let code = unsafe { ParseIX(self.as_raw(), description.as_ptr().cast(), ix) };
        if code == 0 { Ok(()) } else { Err(code) }
    }
}
