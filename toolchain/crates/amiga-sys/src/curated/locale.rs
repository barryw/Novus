// Reviewed methods of the locale.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 locale.doc Autodocs.

/// How [`Library::StrnCmp`] compares.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Collation {
    /// `SC_ASCII`: by character code, ignoring case.
    Ascii = t::SC_ASCII,
    /// `SC_COLLATE1`: by the locale's primary order, which ignores case and
    /// diacritical marks.
    Collate1 = t::SC_COLLATE1,
    /// `SC_COLLATE2`: by the primary order, then by the secondary one. The
    /// comparison for sorting what the user sees.
    Collate2 = t::SC_COLLATE2,
}

/// An open locale from [`Library::OpenLocale`], closed when dropped, or
/// when the program ends if it is forgotten (see [`crate::exit`]).
pub struct OpenedLocale<'a> {
    library: core::marker::PhantomData<&'a Library>,
    locale: core::ptr::NonNull<t::Locale>,
    held: crate::exit::Tracked<HeldLocale>,
}

/// A locale to close, listed by [`crate::exit`].
struct HeldLocale {
    library: Base,
    locale: *mut t::Locale,
}

impl Drop for HeldLocale {
    fn drop(&mut self) {
        // SAFETY: OpenLocale returned this locale and nothing else closes it;
        // any task may close one.
        unsafe { CloseLocale(self.library, self.locale) };
    }
}

impl<'a> OpenedLocale<'a> {
    /// Takes over a locale obtained elsewhere. With no memory to list it,
    /// the locale is closed and the result is `None`.
    ///
    /// # Safety
    /// `locale` must come from `OpenLocale` and be closed by nothing else.
    pub unsafe fn from_raw(library: &'a Library, locale: core::ptr::NonNull<t::Locale>) -> Option<Self> {
        let state = HeldLocale { library: library.as_raw(), locale: locale.as_ptr() };
        // SAFETY: the value borrows `library`; an unlisted state closes the locale when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, library.parent()) }.ok()?;
        Some(Self { library: core::marker::PhantomData, locale, held })
    }

    /// The `Locale` structure, for raw vector calls and for reading its
    /// fields. It is read-only and valid until the locale is closed.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::Locale> { self.locale }

    /// Gives up the locale without closing it.
    ///
    /// # Safety
    /// Something must close the locale: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::Locale> {
        let this = core::mem::ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so its state is moved out once.
        core::mem::forget(unsafe { core::ptr::read(&this.held) }.into_inner());
        this.locale
    }
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and close the state under it.
impl Drop for OpenedLocale<'_> {
    fn drop(&mut self) {}
}

/// An open message catalog from [`Library::OpenCatalogA`], closed when
/// dropped, or when the program ends if it is forgotten (see [`crate::exit`]).
pub struct Catalog<'a> {
    library: core::marker::PhantomData<&'a Library>,
    catalog: core::ptr::NonNull<t::Catalog>,
    held: crate::exit::Tracked<HeldCatalog>,
}

/// A catalog to close, listed by [`crate::exit`].
struct HeldCatalog {
    library: Base,
    catalog: *mut t::Catalog,
}

impl Drop for HeldCatalog {
    fn drop(&mut self) {
        // SAFETY: OpenCatalogA returned this catalog and nothing else closes
        // it; any task may close one.
        unsafe { CloseCatalog(self.library, self.catalog) };
    }
}

impl<'a> Catalog<'a> {
    /// Takes over a catalog obtained elsewhere. With no memory to list it,
    /// the catalog is closed and the result is `None`.
    ///
    /// # Safety
    /// `catalog` must come from `OpenCatalogA`, of a well-formed catalog
    /// file, and be closed by nothing else; whatever was passed to
    /// `OpenCatalogA` must outlive this value.
    pub unsafe fn from_raw(library: &'a Library, catalog: core::ptr::NonNull<t::Catalog>) -> Option<Self> {
        let state = HeldCatalog { library: library.as_raw(), catalog: catalog.as_ptr() };
        // SAFETY: the value borrows `library`; an unlisted state closes the catalog when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, library.parent()) }.ok()?;
        Some(Self { library: core::marker::PhantomData, catalog, held })
    }

    /// The `Catalog` structure, for raw vector calls. It is read-only and
    /// valid until the catalog is closed.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::Catalog> { self.catalog }

    /// Gives up the catalog without closing it.
    ///
    /// # Safety
    /// Something must close the catalog: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::Catalog> {
        let this = core::mem::ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so its state is moved out once.
        core::mem::forget(unsafe { core::ptr::read(&this.held) }.into_inner());
        this.catalog
    }
}

// As for `OpenedLocale`: the impl keeps what this value borrows, the name it
// was opened with among them, alive until it is dropped.
impl Drop for Catalog<'_> {
    fn drop(&mut self) {}
}

impl Library {
    /// True for a character above 0xFF, which no version is asked about.
    /// The built-in routines before V46 look such a character up beyond the
    /// end of their tables, and the Autodoc promises the V46 fix only for
    /// the built-in routines, which a language or charset driver replaces.
    fn beyond_table(&self, character: t::ULONG) -> bool {
        character > 0xFF
    }

    /// Opens the locale saved in the preferences file `name`, or the
    /// system's default locale for `None` (`OpenLocale`). `None` is
    /// returned when the file cannot be loaded, or when the caller is not a
    /// process, which loading from disk needs. The locale is closed when the
    /// result is dropped.
    ///
    /// ```no_run
    /// use amiga_sys::types::DAY_1;
    /// let locale = amiga_sys::Locale::open(38)?;
    /// let current = locale.OpenLocale(None).ok_or("no locale")?;
    /// let sunday = locale.GetLocaleStr(&current, DAY_1).ok_or("no day name")?;
    /// let upper = locale.ConvToUpper(&current, u32::from(b'a'));
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn OpenLocale<'a>(&'a self, name: impl Into<Option<&'a core::ffi::CStr>>) -> Option<OpenedLocale<'a>> {
        if !crate::in_process() {
            return None;
        }
        let name = name.into().map_or(core::ptr::null(), |name| name.as_ptr().cast());
        // SAFETY: the name is NUL-terminated or NULL, outlives the locale,
        // and the caller is a process.
        let locale = core::ptr::NonNull::new(unsafe { OpenLocale(self.as_raw(), name) })?;
        // SAFETY: the library opened the locale for this call.
        unsafe { OpenedLocale::from_raw(self, locale) }
    }

    /// Closes a locale (`CloseLocale`), as dropping it does.
    pub fn CloseLocale(&self, locale: OpenedLocale<'_>) {
        drop(locale);
    }

    /// Opens the message catalog `name` in the language of `locale`, or of
    /// the system's default locale for `None` (`OpenCatalogA`).
    /// `builtInLanguage` is the language of the program's own strings
    /// (`OC_BuiltInLanguage`), or `None` if it has none; `language` asks for
    /// one language whatever the user prefers (`OC_Language`); `version`
    /// must match the catalog's exactly unless it is zero (`OC_Version`).
    ///
    /// `None` is not a fault: it is returned when the program's own strings
    /// are already in the right language, when no catalog is found, and
    /// when the caller is not a process. [`Library::GetCatalogStr`] takes it
    /// and returns the program's own strings. The catalog is closed when the
    /// result is dropped.
    ///
    /// # Safety
    /// Every file the library can find under this name (in
    /// `PROGDIR:Catalogs/` and `LOCALE:Catalogs/`, in the directory of each
    /// language tried) must be a well-formed catalog. The library reports
    /// practically no corruption of a catalog's contents, and
    /// [`Library::GetCatalogStr`] reads the strings of the opened catalog up
    /// to the NUL the file is trusted to hold.
    ///
    /// ```no_run
    /// let locale = amiga_sys::Locale::open(38)?;
    /// // SAFETY: the catalogs installed with the program were made by CatComp.
    /// let catalog = unsafe { locale.OpenCatalogA(None, c"WizPaint.catalog", Some(c"english"), None, 0) };
    /// let quit = locale.GetCatalogStr(catalog.as_ref(), 12, c"Quit");
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub unsafe fn OpenCatalogA<'a>(&'a self, locale: Option<&'a OpenedLocale<'_>>, name: &'a core::ffi::CStr, builtInLanguage: Option<&'a core::ffi::CStr>, language: Option<&'a core::ffi::CStr>, version: u16) -> Option<Catalog<'a>> {
        if !crate::in_process() {
            return None;
        }
        let built_in: *const core::ffi::c_char = builtInLanguage.map_or(core::ptr::null(), core::ffi::CStr::as_ptr);
        let mut tags = crate::Tags::new().tag(t::OC_BuiltInLanguage, built_in).tag(t::OC_Version, version);
        if let Some(language) = language {
            tags = tags.tag(t::OC_Language, language);
        }
        let locale = locale.map_or(core::ptr::null_mut(), |locale| locale.locale.as_ptr());
        // SAFETY: the locale is open or NULL; the strings are NUL-terminated
        // and, with the locale, outlive the catalog; the tag list holds only
        // these tags and ends with TAG_DONE; the caller is a process and
        // vouches for the catalog files.
        let catalog = core::ptr::NonNull::new(unsafe { OpenCatalogA(self.as_raw(), locale, name.as_ptr().cast(), tags.as_ptr()) })?;
        // SAFETY: the library opened the catalog for this call, from a file
        // the caller vouches for, and what it was given outlives the result.
        unsafe { Catalog::from_raw(self, catalog) }
    }

    /// Closes a catalog (`CloseCatalog`), as dropping it does.
    pub fn CloseCatalog(&self, catalog: Catalog<'_>) {
        drop(catalog);
    }

    /// String `stringNum` of the catalog, or `defaultString` when the
    /// catalog is `None` or has no such string (`GetCatalogStr`). The result
    /// is valid while the catalog stays open.
    pub fn GetCatalogStr<'c>(&self, catalog: Option<&'c Catalog<'_>>, stringNum: t::LONG, defaultString: &'c core::ffi::CStr) -> &'c core::ffi::CStr {
        let Some(catalog) = catalog else { return defaultString };
        // SAFETY: the catalog is open and the default is NUL-terminated.
        let string = unsafe { GetCatalogStr(self.as_raw(), catalog.catalog.as_ptr(), stringNum, defaultString.as_ptr().cast()) };
        if string.is_null() {
            return defaultString;
        }
        // SAFETY: the result is the default or a string of the catalog,
        // read-only and valid while the catalog is open, and NUL-terminated
        // because whoever opened the catalog vouched for its file.
        unsafe { core::ffi::CStr::from_ptr(string.cast()) }
    }

    /// One of the locale's standard strings, such as `DAY_1` or `YESSTR`
    /// (`GetLocaleStr`); `None` for a number that names no string. The
    /// result is valid while the locale stays open.
    pub fn GetLocaleStr<'l>(&self, locale: &'l OpenedLocale<'_>, stringNum: t::ULONG) -> Option<&'l core::ffi::CStr> {
        // SAFETY: the locale is open; a number out of bounds returns NULL.
        let string = unsafe { GetLocaleStr(self.as_raw(), locale.locale.as_ptr(), stringNum) };
        // SAFETY: a NUL-terminated string of the locale, read-only and valid
        // while the locale is open.
        (!string.is_null()).then(|| unsafe { core::ffi::CStr::from_ptr(string.cast()) })
    }

    /// The lower case form of a character, or the character itself
    /// (`ConvToLower`). A character above 0xFF is returned unchanged without
    /// calling the library: its built-in routine reads beyond its table
    /// before V46, and the Autodoc promises nothing for the routine of a
    /// language driver in any version. Use the raw vector for a multi-byte
    /// character set whose driver is known to take such characters.
    pub fn ConvToLower(&self, locale: &OpenedLocale<'_>, character: t::ULONG) -> t::ULONG {
        if self.beyond_table(character) {
            return character;
        }
        // SAFETY: the locale is open and the character is at most 0xFF.
        unsafe { ConvToLower(self.as_raw(), locale.locale.as_ptr(), character) }
    }

    /// The upper case form of a character, or the character itself
    /// (`ConvToUpper`). A character above 0xFF is returned unchanged without
    /// calling the library: its built-in routine reads beyond its table
    /// before V46, and the Autodoc promises nothing for the routine of a
    /// language driver in any version. Use the raw vector for a multi-byte
    /// character set whose driver is known to take such characters.
    pub fn ConvToUpper(&self, locale: &OpenedLocale<'_>, character: t::ULONG) -> t::ULONG {
        if self.beyond_table(character) {
            return character;
        }
        // SAFETY: the locale is open and the character is at most 0xFF.
        unsafe { ConvToUpper(self.as_raw(), locale.locale.as_ptr(), character) }
    }

    /// True for a letter or digit (`IsAlNum`). False for any character
    /// above 0xFF without calling the library, as for all the `Is` tests:
    /// see [`Library::ConvToLower`].
    pub fn IsAlNum(&self, locale: &OpenedLocale<'_>, character: t::ULONG) -> bool {
        // SAFETY: the locale is open and the character is at most 0xFF.
        !self.beyond_table(character) && unsafe { IsAlNum(self.as_raw(), locale.locale.as_ptr(), character) } != 0
    }

    /// True for a letter (`IsAlpha`).
    pub fn IsAlpha(&self, locale: &OpenedLocale<'_>, character: t::ULONG) -> bool {
        // SAFETY: the locale is open and the character is at most 0xFF.
        !self.beyond_table(character) && unsafe { IsAlpha(self.as_raw(), locale.locale.as_ptr(), character) } != 0
    }

    /// True for a control character (`IsCntrl`).
    pub fn IsCntrl(&self, locale: &OpenedLocale<'_>, character: t::ULONG) -> bool {
        // SAFETY: the locale is open and the character is at most 0xFF.
        !self.beyond_table(character) && unsafe { IsCntrl(self.as_raw(), locale.locale.as_ptr(), character) } != 0
    }

    /// True for a decimal digit (`IsDigit`).
    pub fn IsDigit(&self, locale: &OpenedLocale<'_>, character: t::ULONG) -> bool {
        // SAFETY: the locale is open and the character is at most 0xFF.
        !self.beyond_table(character) && unsafe { IsDigit(self.as_raw(), locale.locale.as_ptr(), character) } != 0
    }

    /// True for a visible character (`IsGraph`).
    pub fn IsGraph(&self, locale: &OpenedLocale<'_>, character: t::ULONG) -> bool {
        // SAFETY: the locale is open and the character is at most 0xFF.
        !self.beyond_table(character) && unsafe { IsGraph(self.as_raw(), locale.locale.as_ptr(), character) } != 0
    }

    /// True for a lower case letter (`IsLower`).
    pub fn IsLower(&self, locale: &OpenedLocale<'_>, character: t::ULONG) -> bool {
        // SAFETY: the locale is open and the character is at most 0xFF.
        !self.beyond_table(character) && unsafe { IsLower(self.as_raw(), locale.locale.as_ptr(), character) } != 0
    }

    /// The `IsPrint` test, which the Autodoc describes only as "test if
    /// blank".
    pub fn IsPrint(&self, locale: &OpenedLocale<'_>, character: t::ULONG) -> bool {
        // SAFETY: the locale is open and the character is at most 0xFF.
        !self.beyond_table(character) && unsafe { IsPrint(self.as_raw(), locale.locale.as_ptr(), character) } != 0
    }

    /// True for a punctuation character (`IsPunct`).
    pub fn IsPunct(&self, locale: &OpenedLocale<'_>, character: t::ULONG) -> bool {
        // SAFETY: the locale is open and the character is at most 0xFF.
        !self.beyond_table(character) && unsafe { IsPunct(self.as_raw(), locale.locale.as_ptr(), character) } != 0
    }

    /// True for a white space character (`IsSpace`).
    pub fn IsSpace(&self, locale: &OpenedLocale<'_>, character: t::ULONG) -> bool {
        // SAFETY: the locale is open and the character is at most 0xFF.
        !self.beyond_table(character) && unsafe { IsSpace(self.as_raw(), locale.locale.as_ptr(), character) } != 0
    }

    /// True for an upper case letter (`IsUpper`). Before V46 the built-in
    /// routine also answers true for 0xDF and 0xD7.
    pub fn IsUpper(&self, locale: &OpenedLocale<'_>, character: t::ULONG) -> bool {
        // SAFETY: the locale is open and the character is at most 0xFF.
        !self.beyond_table(character) && unsafe { IsUpper(self.as_raw(), locale.locale.as_ptr(), character) } != 0
    }

    /// True for a hexadecimal digit (`IsXDigit`).
    pub fn IsXDigit(&self, locale: &OpenedLocale<'_>, character: t::ULONG) -> bool {
        // SAFETY: the locale is open and the character is at most 0xFF.
        !self.beyond_table(character) && unsafe { IsXDigit(self.as_raw(), locale.locale.as_ptr(), character) } != 0
    }

    /// Compares two strings by the locale's rules (`StrnCmp`): at most
    /// `length` characters of each, or all of both for `None`. Before V46
    /// the built-in collation table misplaces some characters above `z`.
    pub fn StrnCmp(&self, locale: &OpenedLocale<'_>, string1: &core::ffi::CStr, string2: &core::ffi::CStr, length: Option<usize>, type_: Collation) -> core::cmp::Ordering {
        // No more than up to and including the shorter string's NUL, so
        // that neither string is read beyond its end whatever the length.
        let limit = string1.to_bytes().len().min(string2.to_bytes().len()) + 1;
        let length = match length {
            None => -1,
            Some(0) => return core::cmp::Ordering::Equal,
            Some(length) => length.min(limit).min(i32::MAX as usize) as t::LONG,
        };
        // SAFETY: the locale is open, both strings are NUL-terminated and
        // at least `length` bytes long with the NUL, and the type is one of
        // the three the library defines.
        let result = unsafe { StrnCmp(self.as_raw(), locale.locale.as_ptr(), string1.as_ptr().cast(), string2.as_ptr().cast(), length, type_ as t::ULONG) };
        result.cmp(&0)
    }
}
