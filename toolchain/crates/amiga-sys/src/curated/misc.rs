// Reviewed methods of the misc.resource handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 misc.doc Autodocs.

/// The hardware [`Library::AllocMiscResource`] reserves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Unit {
    /// `MR_SERIALPORT`: the serial port's data registers.
    SerialPort = t::MR_SERIALPORT,
    /// `MR_SERIALBITS`: the serial port's control lines.
    SerialBits = t::MR_SERIALBITS,
    /// `MR_PARALLELPORT`: the parallel port's data lines.
    ParallelPort = t::MR_PARALLELPORT,
    /// `MR_PARALLELBITS`: the parallel port's control lines.
    ParallelBits = t::MR_PARALLELBITS,
}

/// A unit this program has reserved, given back when dropped. Owning it is
/// the right to use that hardware; the hardware registers themselves are
/// still reached with `unsafe` code.
pub struct MiscResource<'a> {
    misc: &'a Library,
    unit: Unit,
}

impl<'a> MiscResource<'a> {
    /// Wraps a unit reserved elsewhere, which this value then owns.
    ///
    /// # Safety
    /// The calling task must have allocated `unit` with the raw
    /// `AllocMiscResource`, and nothing else may free it.
    pub unsafe fn from_raw(misc: &'a Library, unit: Unit) -> Self { Self { misc, unit } }

    /// The unit, for raw vector calls with `unit as u32`.
    pub fn as_raw(&self) -> Unit { self.unit }

    /// Gives up the unit without freeing it; free it with the raw
    /// `FreeMiscResource`, from the same task.
    pub fn into_raw(self) -> Unit {
        let unit = self.unit;
        core::mem::forget(self);
        unit
    }
}

impl Drop for MiscResource<'_> {
    fn drop(&mut self) {
        // SAFETY: AllocMiscResource gave this task the unit and nothing else
        // frees it; the handle it borrows cannot leave the task.
        unsafe { FreeMiscResource(self.misc.as_raw(), self.unit as t::ULONG) };
    }
}

impl Library {
    /// Reserves a unit of hardware for this program (`AllocMiscResource`).
    /// `name` tells the user who holds it. The resource keeps the pointer
    /// and hands it to every later caller that finds the unit taken, and a
    /// unit stays taken when its guard is leaked, so the name must be
    /// `'static`. When another program holds the unit, the error is a
    /// pointer to the name it gave, which is only valid while it holds on.
    ///
    /// ```no_run
    /// use amiga_sys::misc::Unit;
    /// fn take_serial(misc: &amiga_sys::Misc) -> bool {
    ///     let Ok(bits) = misc.AllocMiscResource(Unit::SerialBits, c"my program") else {
    ///         return false;
    ///     };
    ///     // ... the serial control lines are this program's until `bits` is dropped.
    ///     true
    /// }
    /// ```
    pub fn AllocMiscResource<'a>(&'a self, unitNum: Unit, name: &'static core::ffi::CStr) -> Result<MiscResource<'a>, core::ptr::NonNull<t::UBYTE>> {
        // SAFETY: the unit is one of the four that exist and the name is
        // NUL-terminated and never freed, as the resource
        // keeps the pointer until the unit is freed, which may be never.
        let owner = unsafe { AllocMiscResource(self.as_raw(), unitNum as t::ULONG, name.as_ptr().cast()) };
        match core::ptr::NonNull::new(owner) {
            Some(owner) => Err(owner),
            None => Ok(MiscResource { misc: self, unit: unitNum }),
        }
    }

    /// Gives a unit back (`FreeMiscResource`), as dropping it does.
    pub fn FreeMiscResource(&self, unitNum: MiscResource<'_>) {
        drop(unitNum);
    }
}
