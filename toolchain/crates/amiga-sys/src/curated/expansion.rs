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
/// [`Library::ObtainConfigBinding`]; given up when dropped.
pub struct ConfigBinding<'a> {
    expansion: &'a Library,
}

impl<'a> ConfigBinding<'a> {
    /// Takes over a binding lock obtained elsewhere.
    ///
    /// # Safety
    /// The calling task must hold the lock from a raw `ObtainConfigBinding`
    /// that nothing else releases.
    pub unsafe fn from_raw(expansion: &'a Library) -> Self { Self { expansion } }

    /// Keeps the lock held; release it with the raw `ReleaseConfigBinding`,
    /// from the same task.
    pub fn into_raw(self) {
        core::mem::forget(self);
    }
}

impl Drop for ConfigBinding<'_> {
    fn drop(&mut self) {
        // SAFETY: this task obtained the lock once for this value.
        unsafe { ReleaseConfigBinding(self.expansion.as_raw()) };
    }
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
    /// dropped.
    pub fn ObtainConfigBinding(&self) -> ConfigBinding<'_> {
        // SAFETY: takes no arguments; the result releases the lock once.
        unsafe { ObtainConfigBinding(self.as_raw()) };
        ConfigBinding { expansion: self }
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
