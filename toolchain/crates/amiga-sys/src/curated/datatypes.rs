// Reviewed methods of the datatypes.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 datatypes.doc Autodocs.

/// The data [`Library::ObtainDataTypeA`] examines.
#[derive(Clone, Copy)]
pub enum DataSource<'s> {
    /// `DTST_FILE`: the file or directory a lock is on. The lock stays the
    /// caller's: the Autodoc does not say so, but the NDK's own caller
    /// (`Tools/AG2HTML/ag2html.c`) unlocks its lock after the call.
    File(&'s crate::dos::Lock<'s>),
    /// `DTST_MEMORY`: the bytes of a file held in memory. Needs version 44
    /// and at least one byte.
    Memory(&'s [u8]),
}

/// A data type descriptor from [`Library::ObtainDataTypeA`], released when
/// dropped, or when the program ends if it is forgotten (see [`crate::exit`]).
pub struct DataType<'a> {
    datatypes: core::marker::PhantomData<&'a Library>,
    datatype: core::ptr::NonNull<t::DataType>,
    held: crate::exit::Tracked<HeldDataType>,
}

/// A descriptor to release, listed by [`crate::exit`].
struct HeldDataType {
    datatypes: Base,
    datatype: *mut t::DataType,
}

impl Drop for HeldDataType {
    fn drop(&mut self) {
        // SAFETY: ObtainDataTypeA returned this descriptor and nothing else
        // releases it; any task may release one.
        unsafe { ReleaseDataType(self.datatypes, self.datatype) };
    }
}

impl<'a> DataType<'a> {
    /// Takes over a descriptor obtained elsewhere. With no memory to list
    /// it, the descriptor is released and the result is `None`.
    ///
    /// # Safety
    /// `datatype` must be a result of the raw `ObtainDataTypeA`, or a
    /// descriptor locked with `LockDataType`, that nothing else releases.
    pub unsafe fn from_raw(datatypes: &'a Library, datatype: core::ptr::NonNull<t::DataType>) -> Option<Self> {
        let state = HeldDataType { datatypes: datatypes.as_raw(), datatype: datatype.as_ptr() };
        // SAFETY: the value borrows `datatypes`; an unlisted state releases the descriptor when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, datatypes.parent()) }.ok()?;
        Some(Self { datatypes: core::marker::PhantomData, datatype, held })
    }

    /// The descriptor, for raw vector calls. It is read-only.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::DataType> { self.datatype }

    /// Gives up the descriptor without releasing it.
    ///
    /// # Safety
    /// Something must release the descriptor: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::DataType> {
        let this = core::mem::ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so its state is moved out once.
        core::mem::forget(unsafe { core::ptr::read(&this.held) }.into_inner());
        this.datatype
    }

    /// The descriptor's `DataTypeHeader`, if it has one.
    fn header(&self) -> Option<&t::DataTypeHeader> {
        // SAFETY: the descriptor and its header are valid and unchanged
        // while this value holds the descriptor.
        unsafe { (*self.datatype.as_ptr()).dtn_Header.as_ref() }
    }

    /// A header string, if it is there.
    fn string(&self, text: t::STRPTR) -> Option<&core::ffi::CStr> {
        // SAFETY: a non-NULL header string is NUL-terminated and lives as
        // long as the descriptor is held.
        (!text.is_null()).then(|| unsafe { core::ffi::CStr::from_ptr(text.cast()) })
    }

    /// The descriptive name of the type (`dth_Name`), such as `ILBM`.
    pub fn name(&self) -> Option<&core::ffi::CStr> { self.string(self.header()?.dth_Name) }

    /// The base name of the type (`dth_BaseName`), such as `ilbm`.
    pub fn base_name(&self) -> Option<&core::ffi::CStr> { self.string(self.header()?.dth_BaseName) }

    /// The group the type is in (`dth_GroupID`), such as `GID_PICTURE`; zero
    /// if the descriptor has no header.
    pub fn group_id(&self) -> t::ULONG { self.header().map_or(0, |header| header.dth_GroupID) }

    /// The type's own identifier (`dth_ID`); zero if the descriptor has no
    /// header.
    pub fn id(&self) -> t::ULONG { self.header().map_or(0, |header| header.dth_ID) }
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and release the state under it.
impl Drop for DataType<'_> {
    fn drop(&mut self) {}
}

/// A data type object from [`Library::NewDTObjectA`], disposed of when
/// dropped, or when the program ends if it is forgotten (see [`crate::exit`]).
pub struct DTObject<'a> {
    datatypes: core::marker::PhantomData<&'a Library>,
    object: core::ptr::NonNull<t::Object>,
    held: crate::exit::Tracked<HeldObject>,
}

/// An object to dispose of, listed by [`crate::exit`].
struct HeldObject {
    datatypes: Base,
    object: *mut t::Object,
}

impl Drop for HeldObject {
    fn drop(&mut self) {
        // SAFETY: NewDTObjectA returned this object and nothing else disposes
        // of it; it is in no window, as its guard's maker promised.
        unsafe { DisposeDTObject(self.datatypes, self.object) };
    }
}

impl<'a> DTObject<'a> {
    /// Takes over an object obtained elsewhere. With no memory to list it,
    /// the object is disposed of and the result is `None`.
    ///
    /// # Safety
    /// `object` must be a result of the raw `NewDTObjectA` that nothing else
    /// disposes of; everything its creation tags referred to must stay valid
    /// while this value lives, and the object must be out of every window
    /// (`RemoveDTObject`) before this value is dropped or the program ends.
    pub unsafe fn from_raw(datatypes: &'a Library, object: core::ptr::NonNull<t::Object>) -> Option<Self> {
        let state = HeldObject { datatypes: datatypes.as_raw(), object: object.as_ptr() };
        // SAFETY: the value borrows `datatypes`; an unlisted state disposes of the object when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, datatypes.parent()) }.ok()?;
        Some(Self { datatypes: core::marker::PhantomData, object, held })
    }

    /// The object, for raw vector calls. One added to a window with the raw
    /// `AddDTObject` must be removed again before this value is dropped.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::Object> { self.object }

    /// Gives up the object without disposing of it.
    ///
    /// # Safety
    /// Something must dispose of the object: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::Object> {
        let this = core::mem::ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so its state is moved out once.
        core::mem::forget(unsafe { core::ptr::read(&this.held) }.into_inner());
        this.object
    }
}

// As for `DataType`: the impl keeps what this value borrows alive until it is dropped.
impl Drop for DTObject<'_> {
    fn drop(&mut self) {}
}

impl Library {
    /// Examines a file or data in memory and returns the descriptor of its
    /// data type (`ObtainDataTypeA`), released when the result is dropped.
    /// `None` on failure, with the reason in `IoErr`; also when the caller is
    /// not a process, for memory when it is empty or the library is older
    /// than version 44, and when there is no memory to list the result.
    ///
    /// ```no_run
    /// use amiga_sys::datatypes::DataSource;
    /// use amiga_sys::dos::Access;
    /// let dos = amiga_sys::Dos::open(37)?;
    /// let datatypes = amiga_sys::Datatypes::open(40)?;
    /// let lock = dos.Lock(c"SYS:Prefs/Presets/pattern.iff", Access::Read)?;
    /// if let Some(kind) = datatypes.ObtainDataTypeA(DataSource::File(&lock)) {
    ///     let picture = kind.group_id() == amiga_sys::types::GID_PICTURE;
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn ObtainDataTypeA<'a>(&'a self, source: DataSource<'a>) -> Option<DataType<'a>> {
        if !crate::in_process() {
            return None;
        }
        let datatype = match source {
            // SAFETY: the handle is a lock that stays held and stays the
            // caller's, as the NDK's own caller of this vector treats it,
            // and the caller is a process.
            DataSource::File(lock) => unsafe { ObtainDataTypeA(self.as_raw(), t::DTST_FILE, lock.as_raw().0 as usize as t::APTR, core::ptr::null()) },
            DataSource::Memory(bytes) => {
                if bytes.is_empty() || self.version() < 44 {
                    return None;
                }
                let tags = crate::Tags::new().tag(t::DTA_SourceAddress, bytes.as_ptr()).tag(t::DTA_SourceSize, bytes.len() as u32);
                // SAFETY: version 44 knows DTST_MEMORY; the tags describe
                // readable memory and end the list.
                unsafe { ObtainDataTypeA(self.as_raw(), t::DTST_MEMORY, core::ptr::null_mut(), tags.as_ptr()) }
            }
        };
        // SAFETY: the library returned the descriptor to this call, and nothing else releases it.
        unsafe { DataType::from_raw(self, core::ptr::NonNull::new(datatype)?) }
    }

    /// Releases a descriptor (`ReleaseDataType`), as dropping it does.
    pub fn ReleaseDataType(&self, dt: DataType<'_>) {
        drop(dt);
    }

    /// Creates a data type object from a file (`NewDTObjectA`), loading the
    /// class for its type. With `group_id` (`DTA_GroupID`, such as
    /// `GID_PICTURE`) a file of another group is refused. `None` on failure,
    /// with the reason in `IoErr`, when the caller is not a process, and when
    /// there is no memory to list the result. The object is disposed of when
    /// the result is dropped.
    ///
    /// ```no_run
    /// let datatypes = amiga_sys::Datatypes::open(40)?;
    /// let picture = datatypes.NewDTObjectA(c"SYS:Prefs/Presets/pattern.iff", Some(amiga_sys::types::GID_PICTURE));
    /// let can_print = picture.is_some_and(|picture| datatypes.GetDTMethods(&picture).contains(&amiga_sys::types::DTM_PRINT));
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn NewDTObjectA<'a>(&'a self, name: &'a core::ffi::CStr, group_id: Option<t::ULONG>) -> Option<DTObject<'a>> {
        if !crate::in_process() {
            return None;
        }
        let mut tags = crate::Tags::new();
        if let Some(group_id) = group_id {
            tags = tags.tag(t::DTA_GroupID, group_id);
        }
        // SAFETY: the name is NUL-terminated and outlives the object, the
        // list is terminated and holds no pointers, and the caller is a process.
        let object = unsafe { NewDTObjectA(self.as_raw(), name.as_ptr().cast(), tags.as_ptr()) };
        // SAFETY: the library made the object for this call, in no window;
        // the name it was made from outlives the result.
        unsafe { DTObject::from_raw(self, core::ptr::NonNull::new(object)?) }
    }

    /// Disposes of an object (`DisposeDTObject`), as dropping it does.
    pub fn DisposeDTObject(&self, o: DTObject<'_>) {
        drop(o);
    }

    /// A localized string of the library (`GetDTString`): the text of a
    /// `DTERROR_` code, or the name of a kind of data, for `DTMSG_TYPE_OFFSET`
    /// plus `DTF_BINARY`, `DTF_ASCII`, `DTF_IFF` or `DTF_MISC`. `None` for
    /// every other number, for `DTERROR_Reserved`, and for a code newer than
    /// the library: the Autodoc does not say what an undefined number does,
    /// so none is passed on. The string is the library's.
    pub fn GetDTString(&self, id: t::ULONG) -> Option<&core::ffi::CStr> {
        let defined = match id {
            t::DTERROR_UNKNOWN_DATATYPE..=t::DTERROR_COULDNT_SEND_MESSAGE => true,
            t::DTERROR_Reserved => false,
            t::DTERROR_COULDNT_OPEN_CLIPBOARD..=t::DTERROR_INVALID_DATA => self.version() >= 40,
            t::DTERROR_NOT_AVAILABLE => self.version() >= 44,
            _ => id.wrapping_sub(t::DTMSG_TYPE_OFFSET) <= t::DTF_MISC,
        };
        if !defined {
            return None;
        }
        // SAFETY: the number is one datatypes/datatypes.h defines for this
        // version of the library.
        let text = unsafe { GetDTString(self.as_raw(), id) };
        // SAFETY: a non-NULL result is a NUL-terminated string the library
        // owns, valid while the library is open, which the borrow ensures.
        (!text.is_null()).then(|| unsafe { core::ffi::CStr::from_ptr(text.cast()) })
    }

    /// The methods an object supports (`GetDTMethods`), without the ~0 that
    /// ends the library's array; empty if it gives none.
    pub fn GetDTMethods<'o>(&self, object: &'o DTObject<'_>) -> &'o [t::ULONG] {
        // SAFETY: the object exists.
        let methods = unsafe { GetDTMethods(self.as_raw(), object.object.as_ptr()) };
        if methods.is_null() {
            return &[];
        }
        let mut count = 0;
        // SAFETY: the array ends with ~0 and is valid until the object is
        // disposed of, which the borrow of the object prevents.
        unsafe {
            while *methods.add(count) != !0 {
                count += 1;
            }
            core::slice::from_raw_parts(methods, count)
        }
    }
}
