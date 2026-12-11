// Reviewed methods of the nonvolatile.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 nonvolatile.doc Autodocs and
// libraries/nonvolatile.h.

/// True for an application or item name the library accepts: 1 to 31
/// characters, none of them `/` or `:`.
fn name_ok(name: &core::ffi::CStr) -> bool {
    let bytes = name.to_bytes();
    (1..=31).contains(&bytes.len()) && !bytes.iter().any(|&byte| byte == b'/' || byte == b':')
}

/// What `GetCopyNV` or `GetNVList` returned, to free with `FreeNVData`,
/// listed by [`crate::exit`].
struct HeldData {
    nv: Base,
    data: *mut core::ffi::c_void,
}

impl Drop for HeldData {
    fn drop(&mut self) {
        // SAFETY: GetCopyNV or GetNVList returned this block and nothing else
        // frees it; any task may free it.
        unsafe { FreeNVData(self.nv, self.data) };
    }
}

/// Lists a block from `GetCopyNV` or `GetNVList`. With no memory for that,
/// the block is freed and the result is `None`.
///
/// # Safety
/// `data` must be such a block of `nv`'s that nothing else frees, and its
/// owner must not outlive `nv`.
unsafe fn hold(nv: &Library, data: *mut core::ffi::c_void) -> Option<crate::exit::Tracked<HeldData>> {
    // SAFETY: as the caller promises; an unlisted state frees the block when dropped.
    unsafe { crate::exit::Tracked::with_parent(HeldData { nv: nv.as_raw(), data }, nv.parent()) }.ok()
}

/// A copy of a stored item, from [`Library::GetCopyNV`], freed when dropped,
/// or when the program ends if it is forgotten (see [`crate::exit`]).
pub struct NVData<'a> {
    nv: core::marker::PhantomData<&'a Library>,
    data: core::ptr::NonNull<u8>,
    held: crate::exit::Tracked<HeldData>,
}

impl<'a> NVData<'a> {
    /// Takes over data obtained elsewhere. With no memory to list it, the
    /// data is freed and the result is `None`.
    ///
    /// # Safety
    /// `data` must be a result of the raw `GetCopyNV` that nothing else frees.
    pub unsafe fn from_raw(nv: &'a Library, data: core::ptr::NonNull<u8>) -> Option<Self> {
        // SAFETY: as the caller promises; the value borrows `nv`.
        let held = unsafe { hold(nv, data.as_ptr().cast()) }?;
        Some(Self { nv: core::marker::PhantomData, data, held })
    }

    /// The first byte.
    pub fn as_ptr(&self) -> *mut u8 { self.data.as_ptr() }

    /// The size of the data in bytes (the header's `SizeNVData`). Items are
    /// stored in units of ten bytes.
    pub fn len(&self) -> usize {
        // SAFETY: the library keeps the block's size in the longword before
        // the data, as `SizeNVData` in libraries/nonvolatile.h reads it.
        (unsafe { self.data.as_ptr().cast::<t::ULONG>().sub(1).read() }).saturating_sub(4) as usize
    }

    /// True when the data has no bytes.
    pub fn is_empty(&self) -> bool { self.len() == 0 }

    /// The stored bytes.
    pub fn as_slice(&self) -> &[u8] {
        // SAFETY: the library filled `len` bytes with the copy and nothing
        // changes them while this value owns the block.
        unsafe { core::slice::from_raw_parts(self.data.as_ptr(), self.len()) }
    }

    /// Gives up the data without freeing it; free it with the raw `FreeNVData`.
    ///
    /// # Safety
    /// Something must free the data: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<u8> {
        let this = core::mem::ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so its state is moved out once.
        core::mem::forget(unsafe { core::ptr::read(&this.held) }.into_inner());
        this.data
    }
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for NVData<'_> {
    fn drop(&mut self) {}
}

/// The items of one application, from [`Library::GetNVList`], freed when
/// dropped, or when the program ends if it is forgotten (see [`crate::exit`]).
pub struct NVList<'a> {
    nv: core::marker::PhantomData<&'a Library>,
    list: core::ptr::NonNull<t::MinList>,
    held: crate::exit::Tracked<HeldData>,
}

impl<'a> NVList<'a> {
    /// Takes over a list obtained elsewhere. With no memory to list it, the
    /// list is freed and the result is `None`.
    ///
    /// # Safety
    /// `list` must be a result of the raw `GetNVList` that nothing else frees
    /// or changes.
    pub unsafe fn from_raw(nv: &'a Library, list: core::ptr::NonNull<t::MinList>) -> Option<Self> {
        // SAFETY: as the caller promises; the value borrows `nv`.
        let held = unsafe { hold(nv, list.as_ptr().cast()) }?;
        Some(Self { nv: core::marker::PhantomData, list, held })
    }

    /// The list of `NVEntry` nodes, for raw access.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::MinList> { self.list }

    /// Gives up the list without freeing it; free it with the raw `FreeNVData`.
    ///
    /// # Safety
    /// Something must free the list: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::MinList> {
        let this = core::mem::ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so its state is moved out once.
        core::mem::forget(unsafe { core::ptr::read(&this.held) }.into_inner());
        this.list
    }

    /// The entries, in list order.
    pub fn iter(&self) -> Entries<'_> {
        // SAFETY: the list is valid until this value frees it.
        Entries { node: unsafe { (*self.list.as_ptr()).mlh_Head }, list: core::marker::PhantomData }
    }
}

// As for `NVData`: the impl keeps what this value borrows alive until it is dropped.
impl Drop for NVList<'_> {
    fn drop(&mut self) {}
}

/// One entry of an [`NVList`].
#[derive(Clone, Copy, Debug)]
pub struct Entry<'l> {
    /// `nve_Name`; empty if the library gave none.
    pub name: &'l core::ffi::CStr,
    /// `nve_Size`. The NDK gives no unit; version 47 counts tens of bytes.
    pub size: t::ULONG,
    /// `nve_Protection`. Test it with `NVEF_DELETE` only: the other bits are
    /// reserved and may be set.
    pub protection: t::ULONG,
}

/// Iterator over an [`NVList`].
pub struct Entries<'l> {
    node: *mut t::MinNode,
    list: core::marker::PhantomData<&'l ()>,
}

impl<'l> Iterator for Entries<'l> {
    type Item = Entry<'l>;

    fn next(&mut self) -> Option<Entry<'l>> {
        // SAFETY: `node` is a node of the borrowed list or its tail, whose
        // successor is NULL; every other node is an NVEntry whose name, if
        // any, is a NUL-terminated string in the same block.
        unsafe {
            let next = (*self.node).mln_Succ;
            if next.is_null() {
                return None;
            }
            let entry = &*self.node.cast::<t::NVEntry>();
            self.node = next;
            let name = if entry.nve_Name.is_null() { c"" } else { core::ffi::CStr::from_ptr(entry.nve_Name.cast()) };
            Some(Entry { name, size: entry.nve_Size, protection: entry.nve_Protection })
        }
    }
}

impl Library {
    /// A copy of the item stored under an application and item name
    /// (`GetCopyNV`). `None` if it does not exist, if memory is short, if a
    /// name is empty, longer than 31 characters or contains `/` or `:`, or if
    /// the caller is not a process. `killRequesters` suppresses system
    /// requesters during the call.
    ///
    /// ```no_run
    /// let nv = amiga_sys::Nonvolatile::open(40)?;
    /// if let Some(scores) = nv.GetCopyNV(c"MyGame", c"scores", true) {
    ///     let first = scores.as_slice().first().copied();
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn GetCopyNV(&self, appName: &core::ffi::CStr, itemName: &core::ffi::CStr, killRequesters: bool) -> Option<NVData<'_>> {
        if !(crate::in_process() && name_ok(appName) && name_ok(itemName)) {
            return None;
        }
        // SAFETY: the caller is a process and both names are NUL-terminated.
        let data = unsafe { GetCopyNV(self.as_raw(), appName.as_ptr().cast(), itemName.as_ptr().cast(), killRequesters as t::BOOL) };
        // SAFETY: the library returned the copy to this call.
        unsafe { NVData::from_raw(self, core::ptr::NonNull::new(data.cast())?) }
    }

    /// Frees a copy of an item (`FreeNVData`), as dropping it does. An
    /// [`NVList`] is freed by dropping it.
    pub fn FreeNVData(&self, data: NVData<'_>) {
        drop(data);
    }

    /// Stores an item (`StoreNV`). The library counts the length in units of
    /// ten bytes, so the data is a slice of ten-byte units. `Err` carries an
    /// `NVERR_` code: `NVERR_BADNAME` also for a name that is empty, longer
    /// than 31 characters or contains `/` or `:`, and `NVERR_FAIL` also for
    /// empty data or a caller that is not a process; in those cases the
    /// library is not called.
    ///
    /// ```no_run
    /// let nv = amiga_sys::Nonvolatile::open(40)?;
    /// let mut scores = [[0u8; 10]; 2];
    /// scores[0][0] = 42;
    /// nv.StoreNV(c"MyGame", c"scores", &scores, true).map_err(|code| format!("StoreNV error {code}"))?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn StoreNV(&self, appName: &core::ffi::CStr, itemName: &core::ffi::CStr, data: &[[u8; 10]], killRequesters: bool) -> Result<(), t::UWORD> {
        if !(name_ok(appName) && name_ok(itemName)) {
            return Err(t::NVERR_BADNAME as t::UWORD);
        }
        if data.is_empty() || !crate::in_process() {
            return Err(t::NVERR_FAIL as t::UWORD);
        }
        // SAFETY: the caller is a process, the names are NUL-terminated and
        // the data is readable for `data.len()` units of ten bytes.
        let error = unsafe { StoreNV(self.as_raw(), appName.as_ptr().cast(), itemName.as_ptr().cast(), data.as_ptr().cast(), data.len() as t::ULONG, killRequesters as t::BOOL) };
        if error == 0 { Ok(()) } else { Err(error) }
    }

    /// Removes an item (`DeleteNV`). False if it is not found, if a name is
    /// empty, longer than 31 characters or contains `/` or `:`, or if the
    /// caller is not a process.
    pub fn DeleteNV(&self, appName: &core::ffi::CStr, itemName: &core::ffi::CStr, killRequesters: bool) -> bool {
        // SAFETY: the caller is a process and both names are NUL-terminated.
        crate::in_process() && name_ok(appName) && name_ok(itemName)
            && unsafe { DeleteNV(self.as_raw(), appName.as_ptr().cast(), itemName.as_ptr().cast(), killRequesters as t::BOOL) } != 0
    }

    /// The size and free space of the nonvolatile storage in use
    /// (`GetNVInfo`); both are zero when there is none. `None` on failure or
    /// when the caller is not a process.
    pub fn GetNVInfo(&self, killRequesters: bool) -> Option<t::NVInfo> {
        if !crate::in_process() {
            return None;
        }
        // SAFETY: the caller is a process.
        let information = core::ptr::NonNull::new(unsafe { GetNVInfo(self.as_raw(), killRequesters as t::BOOL) })?;
        // SAFETY: the library returned an NVInfo, copied here and then freed once.
        unsafe {
            let copy = information.as_ptr().read();
            FreeNVData(self.as_raw(), information.as_ptr().cast());
            Some(copy)
        }
    }

    /// The items stored for an application (`GetNVList`); the list is empty
    /// if there are none. `None` if memory is short, if the name is empty,
    /// longer than 31 characters or contains `/` or `:`, or if the caller is
    /// not a process.
    pub fn GetNVList(&self, appName: &core::ffi::CStr, killRequesters: bool) -> Option<NVList<'_>> {
        if !(crate::in_process() && name_ok(appName)) {
            return None;
        }
        // SAFETY: the caller is a process and the name is NUL-terminated.
        let list = unsafe { GetNVList(self.as_raw(), appName.as_ptr().cast(), killRequesters as t::BOOL) };
        // SAFETY: the library returned the list to this call.
        unsafe { NVList::from_raw(self, core::ptr::NonNull::new(list)?) }
    }

    /// Sets or clears an item's delete protection (`SetNVProtection`). The
    /// delete bit is the only one the library lets a caller set, so the mask
    /// is a `bool`. False if the item does not exist, if a name is empty,
    /// longer than 31 characters or contains `/` or `:`, or if the caller is
    /// not a process.
    pub fn SetNVProtection(&self, appName: &core::ffi::CStr, itemName: &core::ffi::CStr, delete: bool, killRequesters: bool) -> bool {
        let mask = if delete { t::NVEF_DELETE as t::LONG } else { 0 };
        // SAFETY: the caller is a process, both names are NUL-terminated and
        // the mask has no bit but NVEF_DELETE.
        crate::in_process() && name_ok(appName) && name_ok(itemName)
            && unsafe { SetNVProtection(self.as_raw(), appName.as_ptr().cast(), itemName.as_ptr().cast(), mask, killRequesters as t::BOOL) } != 0
    }
}
