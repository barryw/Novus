// Reviewed methods of the expansion.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 expansion.doc Autodocs.

/// An expansion board's entry in the system's list, as
/// [`Library::FindConfigDev`] found it. The system keeps a board's entry for
/// as long as it runs; only `RemConfigDev`, which is `unsafe` and for system
/// code, takes one away.
#[derive(Clone, Copy)]
pub struct ConfigDev<'a> {
    expansion: core::marker::PhantomData<&'a Library>,
    dev: core::ptr::NonNull<t::ConfigDev>,
}

impl<'a> ConfigDev<'a> {
    /// Wraps an entry obtained elsewhere.
    ///
    /// # Safety
    /// `dev` must point to a `ConfigDev` on the system's list that stays
    /// there while this value is used.
    pub unsafe fn from_raw(_expansion: &'a Library, dev: core::ptr::NonNull<t::ConfigDev>) -> Self {
        Self { expansion: core::marker::PhantomData, dev }
    }

    /// The entry, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::ConfigDev> { self.dev }

    /// A copy of the entry: the board's ROM (`cd_Rom`, with manufacturer and
    /// product), its address and its size. The pointers in the copy are the
    /// system's.
    pub fn get(&self) -> t::ConfigDev {
        // SAFETY: the entry is on the system's list and readable.
        unsafe { self.dev.as_ptr().read() }
    }
}

/// The right to bind drivers to boards, from
/// [`Library::ObtainConfigBinding`]; given up when dropped, or when the
/// program ends if it is forgotten (see [`crate::exit`]).
pub struct ConfigBinding<'a> {
    expansion: core::marker::PhantomData<&'a Library>,
    held: crate::exit::Tracked<HeldBinding>,
}

/// A binding lock to release, listed by [`crate::exit`].
struct HeldBinding {
    expansion: Base,
}

impl Drop for HeldBinding {
    fn drop(&mut self) {
        // SAFETY: the lock was obtained once for this value. At exit the task
        // that obtained it may be gone; releasing it from this one is the only
        // way any task ever binds a driver again.
        unsafe { ReleaseConfigBinding(self.expansion) };
    }
}

impl<'a> ConfigBinding<'a> {
    /// Takes over a binding lock obtained elsewhere. With no memory to list
    /// it, the lock is released and the result is `None`.
    ///
    /// # Safety
    /// The calling task must hold the lock from a raw `ObtainConfigBinding`
    /// that nothing else releases.
    pub unsafe fn from_raw(expansion: &'a Library) -> Option<Self> {
        // SAFETY: the value borrows `expansion`; an unlisted state releases the lock when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(HeldBinding { expansion: expansion.as_raw() }, expansion.parent()) }.ok()?;
        Some(Self { expansion: core::marker::PhantomData, held })
    }

    /// Keeps the lock held; release it with the raw `ReleaseConfigBinding`,
    /// from the same task.
    ///
    /// # Safety
    /// Something must release the lock: nothing does at exit.
    pub unsafe fn into_raw(self) {
        let this = core::mem::ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so its state is moved out once.
        core::mem::forget(unsafe { core::ptr::read(&this.held) }.into_inner());
    }
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and release the state under it.
impl Drop for ConfigBinding<'_> {
    fn drop(&mut self) {}
}

impl Library {
    /// Finds the next board with the given manufacturer and product codes
    /// (`FindConfigDev`); -1 matches any. The search starts after
    /// `oldConfigDev`, or at the first board for `None`.
    ///
    /// ```no_run
    /// let expansion = amiga_sys::Expansion::open(37)?;
    /// let mut board = None;
    /// while let Some(found) = expansion.FindConfigDev(board, -1, -1) {
    ///     let entry = found.get();
    ///     let (maker, product) = (entry.cd_Rom.er_Manufacturer, entry.cd_Rom.er_Product);
    ///     board = Some(found);
    /// }
    /// # Ok::<(), amiga_sys::OpenError>(())
    /// ```
    pub fn FindConfigDev<'a>(&'a self, oldConfigDev: impl Into<Option<ConfigDev<'a>>>, manufacturer: t::LONG, product: t::LONG) -> Option<ConfigDev<'a>> {
        let old = oldConfigDev.into().map_or(core::ptr::null(), |old| old.dev.as_ptr().cast_const());
        // SAFETY: `old` is NULL or an entry of the system's list.
        let dev = core::ptr::NonNull::new(unsafe { FindConfigDev(self.as_raw(), old, manufacturer, product) })?;
        Some(ConfigDev { expansion: core::marker::PhantomData, dev })
    }

    /// Waits until no one else is binding drivers to boards and takes that
    /// right (`ObtainConfigBinding`). It is a signal semaphore: the task that
    /// holds it may obtain it again. Others wait until every result is
    /// dropped. `None`, without waiting, when there is no memory to list the
    /// result.
    pub fn ObtainConfigBinding(&self) -> Option<ConfigBinding<'_>> {
        // The memory is taken first, so that a lock obtained is always listed.
        let node = crate::exit::Reserved::new()?;
        // SAFETY: takes no arguments; the listed state releases the lock once,
        // and the value borrows this handle.
        unsafe {
            ObtainConfigBinding(self.as_raw());
            Some(ConfigBinding { expansion: core::marker::PhantomData, held: node.list(HeldBinding { expansion: self.as_raw() }, self.parent()) })
        }
    }

    /// Gives the binding right up (`ReleaseConfigBinding`), as dropping it does.
    pub fn ReleaseConfigBinding(&self, binding: ConfigBinding<'_>) {
        drop(binding);
    }

    /// Copies the library's current binding, what `SetCurrentBinding` last
    /// stored for a driver being configured, into `currentBinding`
    /// (`GetCurrentBinding`). Returns the size of the library's structure.
    /// The pointers copied are only as good as whoever set them: using them
    /// is `unsafe`.
    pub fn GetCurrentBinding(&self, currentBinding: &mut t::CurrentBinding) -> t::ULONG {
        let size = core::mem::size_of::<t::CurrentBinding>() as t::ULONG;
        // SAFETY: the library writes at most `size` bytes to the structure.
        // The SFD declares the pointer CONST although the vector writes through it.
        unsafe { GetCurrentBinding(self.as_raw(), core::ptr::from_mut(currentBinding), size) }
    }
}
