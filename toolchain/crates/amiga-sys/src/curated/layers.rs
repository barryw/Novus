// Reviewed methods of the layers.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 layers.doc Autodocs.

/// A `Layer_Info` from [`Library::NewLayerInfo`], disposed of when dropped.
/// Layers are created in it with the raw vectors, through [`LayerInfo::as_raw`];
/// whoever does so must delete them before this value is dropped.
pub struct LayerInfo<'a> {
    layers: &'a Library,
    info: core::ptr::NonNull<t::Layer_Info>,
}

impl<'a> LayerInfo<'a> {
    /// Wraps a `Layer_Info` obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `info` must be a result of `NewLayerInfo` that nothing else disposes
    /// of, and every layer in it must be deleted before this value is dropped.
    pub unsafe fn from_raw(layers: &'a Library, info: core::ptr::NonNull<t::Layer_Info>) -> Self { Self { layers, info } }

    /// The `Layer_Info`, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::Layer_Info> { self.info }

    /// Gives up the `Layer_Info` without disposing of it.
    pub fn into_raw(self) -> core::ptr::NonNull<t::Layer_Info> {
        let info = self.info;
        core::mem::forget(self);
        info
    }
}

impl Drop for LayerInfo<'_> {
    fn drop(&mut self) {
        // SAFETY: NewLayerInfo returned this Layer_Info and nothing else disposes of it.
        unsafe { DisposeLayerInfo(self.layers.as_raw(), self.info.as_ptr()) };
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
        Some(LayerInfo { layers: self, info })
    }

    /// Returns a `Layer_Info` and the memory attached to it to the system
    /// (`DisposeLayerInfo`), as dropping it does.
    pub fn DisposeLayerInfo(&self, info: LayerInfo<'_>) {
        drop(info);
    }
}
