// Reviewed methods of the diskfont.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 diskfont.doc Autodocs.

/// A font from [`Library::OpenDiskFont`], closed with graphics.library
/// `CloseFont` when dropped, or when the program ends if it is forgotten
/// (see [`crate::exit`]). [`Font::into_text_font`] makes it the font
/// guard the graphics handle's methods take. With the raw graphics vectors
/// (`SetFont`) it is used through [`Font::as_raw`]; a `RastPort` it was set
/// in must be given another font before this value is dropped.
pub struct Font<'a> {
    diskfont: core::marker::PhantomData<&'a Library>,
    font: core::ptr::NonNull<t::TextFont>,
    held: crate::exit::Tracked<HeldFont>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for Font<'_> {
    fn drop(&mut self) {}
}

/// A font to close, listed by [`crate::exit`], with the opening of
/// graphics.library that closes it: diskfont.library does not close fonts.
struct HeldFont {
    graphics: *mut t::Library,
    font: *mut t::TextFont,
}

impl HeldFont {
    /// Gives back the opening of graphics.library.
    fn close_graphics(&self) {
        // SAFETY: the state took this opening and gives it back once.
        unsafe { crate::exec::CloseLibrary(crate::exec_base(), self.graphics) };
    }
}

impl Drop for HeldFont {
    fn drop(&mut self) {
        // SAFETY: OpenDiskFont returned this font and nothing else closes it;
        // the state holds graphics.library open to close it.
        unsafe { crate::graphics::CloseFont(self.graphics.cast(), self.font) };
        self.close_graphics();
    }
}

/// Opens graphics.library for a font's state. It is in ROM on every system
/// this crate supports, so this does not fail in practice.
fn open_graphics() -> Option<*mut t::Library> {
    // SAFETY: the name is NUL-terminated; any version closes fonts.
    let graphics = unsafe { crate::exec::OpenLibrary(crate::exec_base(), crate::graphics::NAME.as_ptr().cast(), 37) };
    (!graphics.is_null()).then_some(graphics)
}

impl<'a> Font<'a> {
    /// Takes an open font obtained elsewhere, which this value then owns.
    /// `None`, with the font closed, when there is no memory to list it for
    /// [`crate::exit`]; the font stays open only if graphics.library cannot
    /// be opened to close it.
    ///
    /// # Safety
    /// `font` must be an open `TextFont` that nothing else closes.
    pub unsafe fn from_raw(diskfont: &'a Library, font: core::ptr::NonNull<t::TextFont>) -> Option<Self> {
        let state = HeldFont { graphics: open_graphics()?, font: font.as_ptr() };
        // SAFETY: the value borrows the handle, so it cannot outlive it.
        let held = unsafe { crate::exit::Tracked::with_parent(state, diskfont.parent()) }.ok()?;
        Some(Self { diskfont: core::marker::PhantomData, font, held })
    }

    /// The font, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::TextFont> { self.font }

    /// Makes the font a graphics.library `TextFont`, which the graphics
    /// handle's `SetFont` and `FontExtent` and `intuition::Window::set_font`
    /// take, and which closes it when dropped. The result borrows both
    /// libraries. `None`, with the font closed, when there is no memory to
    /// list it for [`crate::exit`].
    pub fn into_text_font(self, gfx: &'a crate::graphics::Library) -> Option<crate::graphics::TextFont<'a>> {
        // SAFETY: OpenDiskFont returned the font open for this value, which
        // gives it up here to the result, which closes it.
        unsafe { crate::graphics::TextFont::from_raw(gfx, self.into_raw()) }
    }

    /// Gives up the font without closing it; close it with graphics.library
    /// `CloseFont`.
    ///
    /// # Safety
    /// Something must close it: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::TextFont> {
        let (held, font) = crate::exit::take!(self, held, font);
        let state = core::mem::ManuallyDrop::new(held.into_inner());
        state.close_graphics();
        font
    }
}

/// The font contents of one font from [`Library::NewFontContents`], freed
/// when dropped, or when the program ends if they are forgotten (see
/// [`crate::exit`]): a `FontContentsHeader` followed by its entries.
pub struct FontContents<'a> {
    diskfont: core::marker::PhantomData<&'a Library>,
    header: core::ptr::NonNull<t::FontContentsHeader>,
    held: crate::exit::Tracked<HeldContents>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for FontContents<'_> {
    fn drop(&mut self) {}
}

/// Font contents to dispose of, listed by [`crate::exit`].
struct HeldContents {
    diskfont: Base,
    header: *mut t::FontContentsHeader,
}

impl Drop for HeldContents {
    fn drop(&mut self) {
        // SAFETY: NewFontContents returned this header and nothing else disposes of it.
        unsafe { DisposeFontContents(self.diskfont, self.header) };
    }
}

impl<'a> FontContents<'a> {
    /// Takes font contents obtained elsewhere, which this value then owns.
    /// `None`, with them disposed of, when there is no memory to list them
    /// for [`crate::exit`].
    ///
    /// # Safety
    /// `header` must come from `NewFontContents` of this library and nothing
    /// else may dispose of it.
    pub unsafe fn from_raw(diskfont: &'a Library, header: core::ptr::NonNull<t::FontContentsHeader>) -> Option<Self> {
        let state = HeldContents { diskfont: diskfont.as_raw(), header: header.as_ptr() };
        // SAFETY: the value borrows the handle, so it cannot outlive it.
        let held = unsafe { crate::exit::Tracked::with_parent(state, diskfont.parent()) }.ok()?;
        Some(Self { diskfont: core::marker::PhantomData, header, held })
    }

    /// The header, for raw vector calls and for reading the entries.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::FontContentsHeader> { self.header }

    /// The number of entries that follow the header (`fch_NumEntries`).
    pub fn len(&self) -> usize {
        // SAFETY: NewFontContents returned this header and it is not yet disposed.
        unsafe { self.header.as_ref().fch_NumEntries as usize }
    }

    /// True when the font has no sizes.
    pub fn is_empty(&self) -> bool { self.len() == 0 }

    /// Gives up the contents without freeing them.
    ///
    /// # Safety
    /// Something must dispose of them: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::FontContentsHeader> {
        let (held, header) = crate::exit::take!(self, held, header);
        core::mem::forget(held.into_inner());
        header
    }
}

/// Why [`Library::AvailFonts`] did not fill the buffer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AvailFontsError {
    /// The caller is an Exec task, not a DOS process, and the call was not made.
    NotAProcess,
    /// The buffer is too small by this many bytes.
    TooSmall(usize),
}

impl core::fmt::Display for AvailFontsError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotAProcess => f.write_str("AvailFonts called from a task that is not a process"),
            Self::TooSmall(more) => write!(f, "AvailFonts needs {more} more bytes"),
        }
    }
}

impl core::error::Error for AvailFontsError {}

impl Library {
    /// Opens the font `name` (such as `c"topaz.font"`) at height `ySize`,
    /// loading it from disk if it is not in memory (`OpenDiskFont`). `style`
    /// is a set of `FSF_` bits and `flags` of `FPF_` bits; `FSF_TAGGED` is
    /// cleared because no tag list is passed. `None` when the font cannot be
    /// found, when the caller is not a process, when `ySize` is 0, and when
    /// a part of `name` between `:` and `/` is longer than the 30 characters
    /// the vector handles. The font is closed when the result is dropped.
    ///
    /// `FPF_DESIGNED` is always set, so the font is one of the sizes that
    /// exist, the nearest if `ySize` is not among them, and never one made
    /// by scaling. The Autodoc sets no limit on the sizes the scaler takes,
    /// and diskfont.library V47 was seen to return an outline font at 2047
    /// with a `tf_Modulo` too small for it and to divide by zero at 16384.
    /// A scaled font is opened with the raw vector.
    ///
    /// ```no_run
    /// let diskfont = amiga_sys::Diskfont::open(37)?;
    /// let font = diskfont.OpenDiskFont(c"topaz.font", 8, 0, 0).ok_or("no topaz 8")?;
    /// let raw = font.as_raw();
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn OpenDiskFont(&self, name: &core::ffi::CStr, ySize: u16, style: u8, flags: u8) -> Option<Font<'_>> {
        if !crate::in_process() || ySize == 0 || name.to_bytes().split(|&byte| byte == b'/' || byte == b':').any(|part| part.len() > 30) {
            return None;
        }
        let mut attr = t::TextAttr { ta_Name: name.as_ptr().cast_mut().cast(), ta_YSize: ySize, ta_Style: style & !(t::FSF_TAGGED as u8), ta_Flags: flags | t::FPF_DESIGNED as u8 };
        // The node and graphics.library come first, so that a font once
        // open can always be closed and listed.
        let node = crate::exit::Reserved::new()?;
        let graphics = open_graphics()?;
        // SAFETY: the attributes are a plain TextAttr with a NUL-terminated name, valid during the call, that asks for no scaling, and the caller is a process.
        let Some(font) = core::ptr::NonNull::new(unsafe { OpenDiskFont(self.as_raw(), &mut attr) }) else {
            // SAFETY: gives back the opening just taken.
            unsafe { crate::exec::CloseLibrary(crate::exec_base(), graphics) };
            return None;
        };
        // SAFETY: the font borrows the handle, so it cannot outlive it.
        let held = unsafe { node.list(HeldFont { graphics, font: font.as_ptr() }, self.parent()) };
        Some(Font { diskfont: core::marker::PhantomData, font, held })
    }

    /// Fills `buffer` with an `AvailFontsHeader` followed by an `AvailFonts`
    /// entry (a `TAvailFonts` entry with `AFF_TAGGED`) for each font in memory
    /// (`AFF_MEMORY`), on disk (`AFF_DISK`) or both (`AvailFonts`). The
    /// buffer is of 16-bit words so that the structures in it are aligned;
    /// the font names the entries point to lie inside it too. Flags the
    /// library version does not define are cleared. On
    /// [`AvailFontsError::TooSmall`] nothing in the buffer is usable: call
    /// again with a buffer larger by that many bytes.
    ///
    /// ```no_run
    /// use amiga_sys::types::{AFF_DISK, AFF_MEMORY};
    /// let diskfont = amiga_sys::Diskfont::open(37)?;
    /// let mut buffer = [0u16; 2048];
    /// diskfont.AvailFonts(&mut buffer, AFF_MEMORY | AFF_DISK)?;
    /// let fonts = buffer[0];
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AvailFonts(&self, buffer: &mut [u16], flags: t::ULONG) -> Result<(), AvailFontsError> {
        if !crate::in_process() {
            return Err(AvailFontsError::NotAProcess);
        }
        let mut known = t::AFF_MEMORY | t::AFF_DISK | t::AFF_SCALED | t::AFF_BITMAP | t::AFF_TAGGED;
        if self.version() >= 46 {
            known |= t::AFF_OTAG | t::AFF_TYPE;
        }
        let call = |words: &mut [u16]| {
            let bytes = (words.len() * 2).min(i32::MAX as usize) as t::LONG;
            // SAFETY: the buffer is word-aligned and writable for `bytes` bytes, which hold at least the header, and the caller is a process.
            unsafe { AvailFonts(self.as_raw(), words.as_mut_ptr().cast(), bytes, flags & known) }
        };
        let (short, missing) = if buffer.is_empty() {
            // A buffer with no room for the header: ask with one that has.
            (call(&mut [0u16; 1]), 2)
        } else {
            (call(buffer), 0)
        };
        if short == 0 && missing == 0 { Ok(()) } else { Err(AvailFontsError::TooSmall(short.max(0) as usize + missing)) }
    }

    /// Reads which sizes exist of the font `fontName` (ending in `.font`)
    /// in the fonts directory `fontsLock` (`NewFontContents`). `None` when
    /// the name does not end in `.font` or is too long, on a DOS error, when
    /// there is no memory, and when the caller is not a process. The contents
    /// are freed when the result is dropped.
    ///
    /// ```no_run
    /// use amiga_sys::dos::Access;
    /// let dos = amiga_sys::Dos::open(37)?;
    /// let diskfont = amiga_sys::Diskfont::open(37)?;
    /// let fonts = dos.Lock(c"FONTS:", Access::Read)?;
    /// let sizes = diskfont.NewFontContents(&fonts, c"topaz.font").map_or(0, |contents| contents.len());
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn NewFontContents(&self, fontsLock: &crate::dos::Lock<'_>, fontName: &core::ffi::CStr) -> Option<FontContents<'_>> {
        if !crate::in_process() {
            return None;
        }
        // SAFETY: the lock is held for the call, the name is NUL-terminated and the caller is a process.
        let header = core::ptr::NonNull::new(unsafe { NewFontContents(self.as_raw(), fontsLock.as_raw(), fontName.as_ptr().cast()) })?;
        // SAFETY: NewFontContents made them for this caller.
        unsafe { FontContents::from_raw(self, header) }
    }

    /// Frees font contents (`DisposeFontContents`), as dropping them does.
    pub fn DisposeFontContents(&self, fontContentsHeader: FontContents<'_>) {
        drop(fontContentsHeader);
    }
}
