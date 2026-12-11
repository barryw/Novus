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

/// A unit this program has reserved, given back when dropped, or when the
/// program ends if it is forgotten (see [`crate::exit`]): the resource
/// keeps a pointer to the name given, which is in the program. Owning it is
/// the right to use that hardware; the hardware registers themselves are
/// still reached with `unsafe` code.
pub struct MiscResource<'a> {
    misc: core::marker::PhantomData<&'a Library>,
    unit: Unit,
    held: crate::exit::Tracked<HeldUnit>,
}

/// A unit to free, listed by [`crate::exit`].
struct HeldUnit {
    misc: Base,
    unit: Unit,
}

impl Drop for HeldUnit {
    fn drop(&mut self) {
        // SAFETY: AllocMiscResource gave the unit to this program and nothing
        // else frees it. The resource does not ask which task frees a unit;
        // at exit the one that allocated it may be gone.
        unsafe { FreeMiscResource(self.misc, self.unit as t::ULONG) };
    }
}

impl<'a> MiscResource<'a> {
    /// Takes over a unit reserved elsewhere. With no memory to list it, the
    /// unit is freed and the result is `None`.
    ///
    /// # Safety
    /// The calling task must have allocated `unit` with the raw
    /// `AllocMiscResource`, and nothing else may free it.
    pub unsafe fn from_raw(misc: &'a Library, unit: Unit) -> Option<Self> {
        // SAFETY: the value borrows `misc`; an unlisted state frees the unit when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(HeldUnit { misc: misc.as_raw(), unit }, misc.parent()) }.ok()?;
        Some(Self { misc: core::marker::PhantomData, unit, held })
    }

    /// The unit, for raw vector calls with `unit as u32`.
    pub fn as_raw(&self) -> Unit { self.unit }

    /// Gives up the unit without freeing it; free it with the raw
    /// `FreeMiscResource`, from the same task.
    ///
    /// # Safety
    /// Something must free the unit, before the name it was allocated with
    /// is gone: nothing does at exit.
    pub unsafe fn into_raw(self) -> Unit {
        let this = core::mem::ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so its state is moved out once.
        core::mem::forget(unsafe { core::ptr::read(&this.held) }.into_inner());
        this.unit
    }
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped.
impl Drop for MiscResource<'_> {
    fn drop(&mut self) {}
}

impl Library {
    /// Reserves a unit of hardware for this program (`AllocMiscResource`).
    /// `name` tells the user who holds it. The resource keeps the pointer
    /// and hands it to every later caller that finds the unit taken, and a
    /// unit stays taken when its guard is leaked, so the name must be
    /// `'static`. When another program holds the unit, the error is a
    /// pointer to the name it gave, which is only valid while it holds on.
    /// Without memory to list the result, the unit is freed again and the
    /// error is a pointer to `name`.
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
            // SAFETY: this task allocated the unit just now.
            None => unsafe { MiscResource::from_raw(self, unitNum) }.ok_or(core::ptr::NonNull::from(name).cast()),
        }
    }

    /// Gives a unit back (`FreeMiscResource`), as dropping it does.
    pub fn FreeMiscResource(&self, unitNum: MiscResource<'_>) {
        drop(unitNum);
    }
}
