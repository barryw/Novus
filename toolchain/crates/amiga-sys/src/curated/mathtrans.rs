// Reviewed methods of the mathtrans.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 mathtrans.doc Autodocs.

impl Library {
    /// Returns the sine of `parm`, a fast floating point angle in radians,
    /// and stores its cosine in `cosResult` (`SPSincos`).
    ///
    /// The Autodoc and the FD file pass the cosine's address in D1;
    /// mathtrans.library 47 takes it from A0 and leaves the cosine unwritten.
    /// The address is passed in both, which every version accepts.
    ///
    /// # Safety
    /// `parm` must be a valid fast floating point number: all bits zero, or
    /// bit 31 (the top mantissa bit) set. The library computes with
    /// mathffp.library and hands what it is given on to that library's
    /// `SPDiv`, which a bit pattern that is not a number stops with the
    /// processor's divide-by-zero trap (seen with mathtrans 47 on Kickstart
    /// 3.2). The Autodoc names no number that does harm but does not say that
    /// none does.
    ///
    /// ```no_run
    /// let trans = amiga_sys::Mathtrans::open(37)?;
    /// let mut cosine = 0;
    /// // SAFETY: SPFieee makes a valid fast floating point number.
    /// let sine = unsafe { trans.SPSincos(&mut cosine, trans.SPFieee(0.5)) };
    /// # Ok::<(), amiga_sys::OpenError>(())
    /// ```
    pub unsafe fn SPSincos(&self, cosResult: &mut u32, parm: u32) -> u32 {
        let sine: u32;
        let cosine = core::ptr::from_mut(cosResult) as u32;
        // SAFETY: the base is open, the cosine goes to four writable bytes,
        // and the caller vouches for `parm`. The call may change D0, D1, A0
        // and A1, as every vector may.
        unsafe {
            core::arch::asm!(
                "move.l %a6, -(%sp)",
                "move.l {base}, %a6",
                "jsr (-54, %a6)",
                "move.l (%sp)+, %a6",
                base = in(reg) self.as_raw() as u32,
                inlateout("d0") parm => sine,
                inlateout("d1") cosine => _,
                inlateout("a0") cosine => _,
                lateout("a1") _,
            );
        }
        sine
    }
}
