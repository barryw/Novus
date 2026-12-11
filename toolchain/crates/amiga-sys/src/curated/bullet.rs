// Reviewed methods of the bullet.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 bullet.doc Autodocs.

/// A glyph engine context from [`Library::OpenEngine`], closed when dropped,
/// or when the program ends if it is forgotten (see [`crate::exit`]).
/// Its settings and glyphs are reached with the raw `SetInfoA`,
/// `ObtainInfoA` and `ReleaseInfoA` through [`Engine::as_raw`].
pub struct Engine<'a> {
    bullet: core::marker::PhantomData<&'a Library>,
    engine: core::ptr::NonNull<t::GlyphEngine>,
    held: crate::exit::Tracked<HeldEngine>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for Engine<'_> {
    fn drop(&mut self) {}
}

/// An engine to close, listed by [`crate::exit`].
struct HeldEngine {
    bullet: Base,
    engine: *mut t::GlyphEngine,
}

impl Drop for HeldEngine {
    fn drop(&mut self) {
        // SAFETY: OpenEngine returned this handle and nothing else closes it.
        unsafe { CloseEngine(self.bullet, self.engine) };
    }
}

impl<'a> Engine<'a> {
    /// Takes an engine handle obtained elsewhere, which this value then
    /// owns. `None`, with the engine closed, when there is no memory to list
    /// it for [`crate::exit`].
    ///
    /// # Safety
    /// `engine` must come from `OpenEngine` of this library and nothing else
    /// may close it.
    pub unsafe fn from_raw(bullet: &'a Library, engine: core::ptr::NonNull<t::GlyphEngine>) -> Option<Self> {
        let state = HeldEngine { bullet: bullet.as_raw(), engine: engine.as_ptr() };
        // SAFETY: the value borrows the handle, so it cannot outlive it.
        let held = unsafe { crate::exit::Tracked::with_parent(state, bullet.parent()) }.ok()?;
        Some(Self { bullet: core::marker::PhantomData, engine, held })
    }

    /// The engine handle, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::GlyphEngine> { self.engine }

    /// Gives up the handle without closing it.
    ///
    /// # Safety
    /// Something must close it: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::GlyphEngine> {
        let (held, engine) = crate::exit::take!(self, held, engine);
        core::mem::forget(held.into_inner());
        engine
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
        // SAFETY: OpenEngine made it for this caller.
        unsafe { Engine::from_raw(self, engine) }
    }

    /// Closes a glyph engine context (`CloseEngine`), as dropping it does.
    /// Data obtained through it is released with it.
    pub fn CloseEngine(&self, glyphEngine: Engine<'_>) {
        drop(glyphEngine);
    }
}
