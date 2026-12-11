// Reviewed methods of the layers.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 layers.doc Autodocs.

/// A `Layer_Info` from [`Library::NewLayerInfo`], disposed of when dropped,
/// or when the program ends if it is forgotten (see [`crate::exit`]).
/// Layers are created in it with the raw vectors, through [`LayerInfo::as_raw`];
/// whoever does so must delete them before this value is dropped.
pub struct LayerInfo<'a> {
    layers: core::marker::PhantomData<&'a Library>,
    info: core::ptr::NonNull<t::Layer_Info>,
    held: crate::exit::Tracked<HeldLayerInfo>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for LayerInfo<'_> {
    fn drop(&mut self) {}
}

/// A `Layer_Info` to dispose of, listed by [`crate::exit`].
struct HeldLayerInfo {
    layers: Base,
    info: *mut t::Layer_Info,
}

impl Drop for HeldLayerInfo {
    fn drop(&mut self) {
        // SAFETY: NewLayerInfo returned this Layer_Info and nothing else disposes of it.
        unsafe { DisposeLayerInfo(self.layers, self.info) };
    }
}

impl<'a> LayerInfo<'a> {
    /// Takes a `Layer_Info` obtained elsewhere, which this value then owns.
    /// `None`, with it disposed of, when there is no memory to list it for
    /// [`crate::exit`].
    ///
    /// # Safety
    /// `info` must be a result of `NewLayerInfo` that nothing else disposes
    /// of, and every layer in it must be deleted before this value is dropped.
    pub unsafe fn from_raw(layers: &'a Library, info: core::ptr::NonNull<t::Layer_Info>) -> Option<Self> {
        let state = HeldLayerInfo { layers: layers.as_raw(), info: info.as_ptr() };
        // SAFETY: the value borrows the handle, so it cannot outlive it.
        let held = unsafe { crate::exit::Tracked::with_parent(state, layers.parent()) }.ok()?;
        Some(Self { layers: core::marker::PhantomData, info, held })
    }

    /// The `Layer_Info`, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::Layer_Info> { self.info }

    /// Gives up the `Layer_Info` without disposing of it.
    ///
    /// # Safety
    /// Something must dispose of it: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::Layer_Info> {
        let (held, info) = crate::exit::take!(self, held, info);
        core::mem::forget(held.into_inner());
        info
    }
}

impl Library {
    /// Allocates an empty, unlocked `Layer_Info` (`NewLayerInfo`). `None`
    /// when there is not enough memory. It is disposed of when the result is
    /// dropped.
    ///
    /// ```no_run
    /// let layers = amiga_sys::Layers::open(37)?;
    /// let info = layers.NewLayerInfo().ok_or("no memory")?;
    /// // SAFETY: the Layer_Info is valid and locked once, unlocked once.
    /// unsafe {
    ///     layers.LockLayerInfo(info.as_raw());
    ///     layers.UnlockLayerInfo(info.as_raw());
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn NewLayerInfo(&self) -> Option<LayerInfo<'_>> {
        // SAFETY: NewLayerInfo takes no arguments.
        let info = core::ptr::NonNull::new(unsafe { NewLayerInfo(self.as_raw()) })?;
        // SAFETY: NewLayerInfo made it for this caller.
        unsafe { LayerInfo::from_raw(self, info) }
    }

    /// Returns a `Layer_Info` and the memory attached to it to the system
    /// (`DisposeLayerInfo`), as dropping it does.
    pub fn DisposeLayerInfo(&self, info: LayerInfo<'_>) {
        drop(info);
    }
}
