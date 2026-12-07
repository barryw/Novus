// Reviewed methods of the bullet.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 bullet.doc Autodocs.

/// A glyph engine context from [`Library::OpenEngine`], closed when dropped.
/// Its settings and glyphs are reached with the raw `SetInfoA`,
/// `ObtainInfoA` and `ReleaseInfoA` through [`Engine::as_raw`].
pub struct Engine<'a> {
    bullet: &'a Library,
    engine: core::ptr::NonNull<t::GlyphEngine>,
}

impl<'a> Engine<'a> {
    /// Wraps an engine handle obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `engine` must come from `OpenEngine` of this library and nothing else
    /// may close it.
    pub unsafe fn from_raw(bullet: &'a Library, engine: core::ptr::NonNull<t::GlyphEngine>) -> Self {
        Self { bullet, engine }
    }

    /// The engine handle, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::GlyphEngine> { self.engine }

    /// Gives up the handle without closing it.
    pub fn into_raw(self) -> core::ptr::NonNull<t::GlyphEngine> {
        let engine = self.engine;
        core::mem::forget(self);
        engine
    }
}

impl Drop for Engine<'_> {
    fn drop(&mut self) {
        // SAFETY: OpenEngine returned this handle and nothing else closes it.
        unsafe { CloseEngine(self.bullet.as_raw(), self.engine.as_ptr()) };
    }
}

impl Library {
    /// Creates a glyph engine context (`OpenEngine`). `None` when the
    /// library cannot make one. The context is closed when dropped.
    ///
    /// ```no_run
    /// let bullet = amiga_sys::Bullet::open(37)?;
    /// let engine = bullet.OpenEngine().ok_or("no glyph engine")?;
    /// let raw = engine.as_raw();
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn OpenEngine(&self) -> Option<Engine<'_>> {
        // SAFETY: OpenEngine takes no arguments.
        let engine = core::ptr::NonNull::new(unsafe { OpenEngine(self.as_raw()) })?;
        Some(Engine { bullet: self, engine })
    }

    /// Closes a glyph engine context (`CloseEngine`), as dropping it does.
    /// Data obtained through it is released with it.
    pub fn CloseEngine(&self, glyphEngine: Engine<'_>) {
        drop(glyphEngine);
    }
}
