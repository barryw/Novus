// Reviewed methods of the mathieeesingbas.library handle. Each replaces the
// method ndkgen would generate for the vector of the same name; the raw
// vector stays. Reviewed against the NDK 3.2 mathieeesingbas.doc Autodocs.
//
// Kickstart 3.1's mathieeesingbas.library 40.4 (16.3.93, in the A1200 ROM)
// has two function tables and picks one by `AFF_68881` in `AttnFlags`. In the
// table without a floating point unit, the entries of `IEEESPMul` and
// `IEEESPDiv` point into the table itself: a call runs `ORI.B #$5E,(A4)+`
// (writing a byte wherever A4 points) and then stops at the line-F word
// `$FE5E`, an "unimplemented instruction" crash. Seen under FS-UAE with the
// Kickstart 3.1 A1200 ROM (exec 40.10) on a 68020 without FPU; the table read
// from the ROM image itself. The two methods compute the result here instead
// on that library, in IEEE single precision as the Autodoc asks.

impl Library {
    /// Returns `leftParm * rightParm` (`IEEESPMul`).
    ///
    /// On mathieeesingbas.library 40.4 without a floating point unit, whose
    /// vector is broken (see the top of this file), the product is computed
    /// by the program.
    ///
    /// ```no_run
    /// let math = amiga_sys::Mathieeesingbas::open(37)?;
    /// assert_eq!(math.IEEESPMul(1.5, -4.0), -6.0);
    /// # Ok::<(), amiga_sys::OpenError>(())
    /// ```
    pub fn IEEESPMul(&self, leftParm: t::FLOAT, rightParm: t::FLOAT) -> t::FLOAT {
        if broken_software_path(self) {
            return leftParm * rightParm;
        }
        // SAFETY: the base is this handle's, open; the arguments need nothing more.
        unsafe { IEEESPMul(self.as_raw(), leftParm, rightParm) }
    }

    /// Returns `dividend / divisor` (`IEEESPDiv`).
    ///
    /// On mathieeesingbas.library 40.4 without a floating point unit, whose
    /// vector is broken (see the top of this file), the quotient is computed
    /// by the program.
    ///
    /// ```no_run
    /// let math = amiga_sys::Mathieeesingbas::open(37)?;
    /// assert_eq!(math.IEEESPDiv(7.0, 2.0), 3.5);
    /// # Ok::<(), amiga_sys::OpenError>(())
    /// ```
    pub fn IEEESPDiv(&self, dividend: t::FLOAT, divisor: t::FLOAT) -> t::FLOAT {
        if broken_software_path(self) {
            return dividend / divisor;
        }
        // SAFETY: the base is this handle's, open; the arguments need nothing more.
        unsafe { IEEESPDiv(self.as_raw(), dividend, divisor) }
    }
}

/// True for the library whose `IEEESPMul` and `IEEESPDiv` vectors point into
/// data: version 40.4 using its table for machines without FPU.
// ponytail: matched by version and revision, the only release seen with the
// defect; a jump-table inspection would catch unknown releases too.
fn broken_software_path(library: &Library) -> bool {
    // SAFETY: the base is an open library's, whose Library header is read;
    // ExecBase is valid and AttnFlags is only read.
    let (version, revision, attn) = unsafe {
        let base = &*library.as_raw().cast::<t::Library>();
        (base.lib_Version, base.lib_Revision, (*crate::exec_base()).AttnFlags)
    };
    version == 40 && revision == 4 && attn & t::AFF_68881 as u16 == 0
}
