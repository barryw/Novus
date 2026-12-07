// Reviewed methods of the keymap.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 keymap.doc Autodocs.

/// Why [`Library::MapRawKey`] or [`Library::MapANSI`] produced nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MapError {
    /// The event is not of class `IECLASS_RAWKEY`; the call was not made.
    NotRawKey,
    /// The buffer is too small for the result.
    Overflow,
    /// A character of the string cannot be typed with the key map.
    NotGeneratable,
    /// `MapANSI` failed internally, for example for lack of memory.
    Internal,
}

impl core::fmt::Display for MapError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NotRawKey => "the input event is not a raw key",
            Self::Overflow => "the buffer is too small for the key mapping",
            Self::NotGeneratable => "the key map cannot generate a character",
            Self::Internal => "internal error in MapANSI",
        })
    }
}

impl core::error::Error for MapError {}

/// A key map that stays allocated until the machine is reset, such as the
/// default one [`Library::AskKeyMapDefault`] returns.
#[derive(Clone, Copy)]
pub struct KeyMap<'a> {
    map: core::ptr::NonNull<t::KeyMap>,
    library: core::marker::PhantomData<&'a Library>,
}

impl<'a> KeyMap<'a> {
    /// Wraps a key map obtained elsewhere.
    ///
    /// # Safety
    /// `map` must point to a valid `KeyMap` that, with the tables it points
    /// to, stays valid and unchanged while this value is used.
    pub unsafe fn from_raw(_keymap: &'a Library, map: core::ptr::NonNull<t::KeyMap>) -> Self {
        Self { map, library: core::marker::PhantomData }
    }

    /// The key map, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::KeyMap> { self.map }
}

impl Library {
    /// The key map `MapRawKey` and `MapANSI` use when given none
    /// (`AskKeyMapDefault`). It stays in memory until the machine is reset.
    pub fn AskKeyMapDefault(&self) -> Option<KeyMap<'_>> {
        // SAFETY: AskKeyMapDefault takes no arguments.
        let map = core::ptr::NonNull::new(unsafe { AskKeyMapDefault(self.as_raw()) })?;
        Some(KeyMap { map, library: core::marker::PhantomData })
    }

    /// Converts one raw key event to the bytes the key produces (`MapRawKey`)
    /// and returns how many were put in `buffer`. `keyMap` is the key map to
    /// use, or `None` for the default. Only `ie_Code`, `ie_Qualifier` and the
    /// previous keys in `ie_position` matter; `ie_NextEvent` is not followed.
    ///
    /// A code that, without the key-up bit `IECODE_UP_PREFIX`, is above
    /// `IECODE_KEY_CODE_LAST` (0x77) is no key: it gives `Ok(0)` and the
    /// call is not made, because the Autodoc does not say that the library
    /// keeps such a code inside the key map's tables.
    ///
    /// ```no_run
    /// use amiga_sys::types as t;
    /// let keymap = amiga_sys::Keymap::open(37)?;
    /// let event = t::InputEvent {
    ///     ie_NextEvent: core::ptr::null_mut(),
    ///     ie_Class: t::IECLASS_RAWKEY as u8,
    ///     ie_SubClass: 0,
    ///     ie_Code: 0x20, // the A key
    ///     ie_Qualifier: 0,
    ///     ie_position: t::InputEvent__bindgen_ty_1 { ie_addr: core::ptr::null_mut() },
    ///     ie_TimeStamp: t::timeval { tv_secs: 0, tv_micro: 0 },
    /// };
    /// let mut typed = [0u8; 16];
    /// let length = keymap.MapRawKey(&event, &mut typed, None)?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn MapRawKey<'b>(&self, event: &t::InputEvent, buffer: &mut [u8], keyMap: impl Into<Option<&'b KeyMap<'b>>>) -> Result<usize, MapError> {
        if u32::from(event.ie_Class) != t::IECLASS_RAWKEY as u32 {
            return Err(MapError::NotRawKey);
        }
        if u32::from(event.ie_Code) & !t::IECODE_UP_PREFIX > t::IECODE_KEY_CODE_LAST {
            return Ok(0);
        }
        let length = buffer.len().min(i16::MAX as usize) as t::WORD;
        let map = keyMap.into().map_or(core::ptr::null(), |map| map.map.as_ptr().cast_const());
        // SAFETY: the event is a readable raw key event whose code is a key
        // code (0x00 to 0x77, up or down), the buffer is writable
        // for `length` bytes, and the key map is valid or NULL for the default.
        let actual = unsafe { MapRawKey(self.as_raw(), event, buffer.as_mut_ptr().cast(), length, map) };
        if actual < 0 { Err(MapError::Overflow) } else { Ok(actual as usize) }
    }

    /// Finds the keys that type `string` (`MapANSI`). Each key is a pair of
    /// bytes in `buffer`: the `ie_Code` and the low byte of `ie_Qualifier`
    /// of a raw key event; dead keys come before the key they change. Returns
    /// the number of pairs. `keyMap` is the key map to use, or `None` for the
    /// default.
    pub fn MapANSI<'b>(&self, string: &[u8], buffer: &mut [u8], keyMap: impl Into<Option<&'b KeyMap<'b>>>) -> Result<usize, MapError> {
        if string.is_empty() {
            return Ok(0);
        }
        let count = string.len().min(i32::MAX as usize) as t::LONG;
        let length = (buffer.len() / 2).min(i32::MAX as usize) as t::LONG;
        let map = keyMap.into().map_or(core::ptr::null(), |map| map.map.as_ptr().cast_const());
        // SAFETY: the string is readable for `count` bytes, the buffer is writable
        // for `length` pairs of bytes, and the key map is valid or NULL for the default.
        match unsafe { MapANSI(self.as_raw(), string.as_ptr().cast(), count, buffer.as_mut_ptr().cast(), length, map) } {
            0 => Err(MapError::NotGeneratable),
            -1 => Err(MapError::Overflow),
            actual if actual < 0 => Err(MapError::Internal),
            actual => Ok(actual as usize),
        }
    }
}
