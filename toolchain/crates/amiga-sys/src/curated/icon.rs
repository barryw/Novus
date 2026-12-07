// Reviewed methods of the icon.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 icon.doc Autodocs.

/// The kind of object a default icon stands for, for
/// [`Library::GetDefDiskObject`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum IconType {
    /// `WBDISK`: a volume.
    Disk = t::WBDISK as i32,
    /// `WBDRAWER`: a directory.
    Drawer = t::WBDRAWER as i32,
    /// `WBTOOL`: a program.
    Tool = t::WBTOOL as i32,
    /// `WBPROJECT`: a data file.
    Project = t::WBPROJECT as i32,
    /// `WBGARBAGE`: the trashcan.
    Garbage = t::WBGARBAGE as i32,
    /// `WBDEVICE`: a device with no disk. Not known up to icon.library V40.
    Device = t::WBDEVICE as i32,
    /// `WBKICK`: a Kickstart disk.
    Kick = t::WBKICK as i32,
}

/// An icon in memory, from [`Library::GetDiskObject`] and its relatives,
/// freed when dropped. Its fields are reached through [`DiskObject::as_raw`].
pub struct DiskObject<'a> {
    icon: &'a Library,
    object: core::ptr::NonNull<t::DiskObject>,
}

impl<'a> DiskObject<'a> {
    /// Wraps an icon obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `object` must be a complete `DiskObject` allocated by this
    /// icon.library, and nothing else may free it.
    pub unsafe fn from_raw(icon: &'a Library, object: core::ptr::NonNull<t::DiskObject>) -> Self {
        Self { icon, object }
    }

    /// The icon, for raw vector calls and for reading its fields.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::DiskObject> { self.object }

    /// Gives up the icon without freeing it.
    pub fn into_raw(self) -> core::ptr::NonNull<t::DiskObject> {
        let object = self.object;
        core::mem::forget(self);
        object
    }
}

impl Drop for DiskObject<'_> {
    fn drop(&mut self) {
        // SAFETY: icon.library allocated this icon and nothing else frees it.
        unsafe { FreeDiskObject(self.icon.as_raw(), self.object.as_ptr()) };
    }
}

/// The longest object name the reviewed methods pass on. Each vector appends
/// `.info`, and the NDK does not give the size of the buffer it does that in
/// before V44. AmigaDOS hands a name to a file system as a BSTR, which holds
/// at most 255 characters, so a longer icon file name could never be opened.
pub const MAX_NAME: usize = 255 - ".info".len();

/// The name as a pointer, unless it is longer than [`MAX_NAME`].
fn checked(name: Option<&core::ffi::CStr>) -> Result<t::CONST_STRPTR, crate::dos::Error> {
    match name {
        None => Ok(core::ptr::null()),
        Some(name) if name.to_bytes().len() <= MAX_NAME => Ok(name.as_ptr().cast()),
        Some(_) => Err(crate::dos::Error { code: t::ERROR_INVALID_COMPONENT_NAME as t::LONG }),
    }
}

impl Library {
    /// The calling process, or the reason icon files cannot be reached.
    fn process(&self) -> Result<(), crate::dos::Error> {
        if crate::in_process() { Ok(()) } else { Err(crate::dos::Error::NOT_A_PROCESS) }
    }

    /// The error of the last failed call, taken from the process.
    fn failure(&self) -> crate::dos::Error {
        // SAFETY: only called after `process` succeeded, so the task is a
        // Process, whose `pr_Result2` is what `IoErr` returns.
        crate::dos::Error { code: unsafe { (*(*crate::exec_base()).ThisTask.cast::<t::Process>()).pr_Result2 } }
    }

    /// Reads the icon of the object `name`, given without `.info`
    /// (`GetDiskObject`); with `None` it allocates an empty `DiskObject`
    /// instead. `None` is returned when the icon cannot be read, when there
    /// is no memory, when the caller is not a process, and for a name longer
    /// than [`MAX_NAME`], which is not passed on. The icon is freed when the
    /// result is dropped.
    ///
    /// ```no_run
    /// let icon = amiga_sys::Icon::open(37)?;
    /// let disk = icon.GetDiskObject(c"SYS:Disk").ok_or("no disk icon")?;
    /// let language = icon.FindToolType(&disk, c"LANGUAGE");
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn GetDiskObject<'n>(&self, name: impl Into<Option<&'n core::ffi::CStr>>) -> Option<DiskObject<'_>> {
        self.process().ok()?;
        let name = checked(name.into()).ok()?;
        // SAFETY: the name is NUL-terminated and of a length DOS can use, or NULL, and the caller is a process.
        let object = core::ptr::NonNull::new(unsafe { GetDiskObject(self.as_raw(), name) })?;
        Some(DiskObject { icon: self, object })
    }

    /// Reads the icon of the object `name` as [`Library::GetDiskObject`]
    /// does, with the same checks, and where it has none returns the default
    /// icon for its kind (`GetDiskObjectNew`).
    pub fn GetDiskObjectNew<'n>(&self, name: impl Into<Option<&'n core::ffi::CStr>>) -> Option<DiskObject<'_>> {
        self.process().ok()?;
        let name = checked(name.into()).ok()?;
        // SAFETY: the name is NUL-terminated and of a length DOS can use, or NULL, and the caller is a process.
        let object = core::ptr::NonNull::new(unsafe { GetDiskObjectNew(self.as_raw(), name) })?;
        Some(DiskObject { icon: self, object })
    }

    /// Reads the default icon for a kind of object (`GetDefDiskObject`).
    /// `None` when it cannot be read, when the caller is not a process, and
    /// for [`IconType::Device`] up to icon.library V40, which did not know
    /// that kind.
    pub fn GetDefDiskObject(&self, type_: IconType) -> Option<DiskObject<'_>> {
        self.process().ok()?;
        if type_ == IconType::Device && self.version() <= 40 {
            return None;
        }
        // SAFETY: the type is one this library version knows and the caller is a process.
        let object = core::ptr::NonNull::new(unsafe { GetDefDiskObject(self.as_raw(), type_ as t::LONG) })?;
        Some(DiskObject { icon: self, object })
    }

    /// Frees an icon (`FreeDiskObject`), as dropping it does.
    pub fn FreeDiskObject(&self, diskobj: DiskObject<'_>) {
        drop(diskobj);
    }

    /// Writes an icon as the icon of the object `name`, given without
    /// `.info` (`PutDiskObject`), and tells Workbench about it. A name longer
    /// than [`MAX_NAME`] is refused with `ERROR_INVALID_COMPONENT_NAME` and not
    /// passed on.
    pub fn PutDiskObject(&self, name: &core::ffi::CStr, diskobj: &DiskObject<'_>) -> Result<(), crate::dos::Error> {
        self.process()?;
        let name = checked(Some(name))?;
        // SAFETY: the name is NUL-terminated and of a length DOS can use, the icon is a complete one from icon.library and the caller is a process.
        if unsafe { PutDiskObject(self.as_raw(), name, diskobj.object.as_ptr()) } != 0 { Ok(()) } else { Err(self.failure()) }
    }

    /// Deletes the icon of the object `name`, given without `.info`
    /// (`DeleteDiskObject`), and tells Workbench about it. icon.library V47
    /// reports success when there is no such icon; V37 and V39 report
    /// `ERROR_OBJECT_NOT_FOUND`. A name longer than [`MAX_NAME`] is refused
    /// with `ERROR_INVALID_COMPONENT_NAME` and not passed on.
    pub fn DeleteDiskObject(&self, name: &core::ffi::CStr) -> Result<(), crate::dos::Error> {
        self.process()?;
        let name = checked(Some(name))?;
        // SAFETY: the name is NUL-terminated and of a length DOS can use, and the caller is a process.
        if unsafe { DeleteDiskObject(self.as_raw(), name) } != 0 { Ok(()) } else { Err(self.failure()) }
    }

    /// Finds the tool type `typeName` of an icon and returns its value: the
    /// text after `=`, empty for a tool type with no value (`FindToolType`).
    /// The name is matched without regard to case. `None` when the icon has
    /// no such tool type or no tool types at all.
    pub fn FindToolType<'i>(&self, diskobj: &'i DiskObject<'_>, typeName: &core::ffi::CStr) -> Option<&'i core::ffi::CStr> {
        // SAFETY: the icon is live while borrowed.
        let tool_types = unsafe { diskobj.object.as_ref().do_ToolTypes };
        if tool_types.is_null() {
            return None;
        }
        // SAFETY: an icon from icon.library has a NULL-terminated array of NUL-terminated tool types, and the name is NUL-terminated.
        let value = unsafe { FindToolType(self.as_raw(), tool_types.cast(), typeName.as_ptr().cast()) };
        // SAFETY: the result points into one of the icon's tool type strings, which live as long as the icon.
        (!value.is_null()).then(|| unsafe { core::ffi::CStr::from_ptr(value.cast()) })
    }

    /// True when `value` is one of the alternatives, separated by `|`, in
    /// the tool type value `typeString` (`MatchToolValue`). Case is ignored.
    pub fn MatchToolValue(&self, typeString: &core::ffi::CStr, value: &core::ffi::CStr) -> bool {
        // SAFETY: both strings are NUL-terminated and only read.
        unsafe { MatchToolValue(self.as_raw(), typeString.as_ptr().cast(), value.as_ptr().cast()) != 0 }
    }

    /// Writes the name a copy of `oldname` gets into `newname` and returns
    /// it: `copy_of_name`, `copy_2_of_name` and so on, cut to 30 characters
    /// (`BumpRevision`). Whether the first letter is a capital, and which
    /// names count as copies already, differs between library versions.
    pub fn BumpRevision<'b>(&self, newname: &'b mut [u8; 31], oldname: &core::ffi::CStr) -> &'b core::ffi::CStr {
        // SAFETY: the buffer has the 31 bytes the vector needs and the old name is NUL-terminated and cannot overlap it.
        unsafe { BumpRevision(self.as_raw(), newname.as_mut_ptr(), oldname.as_ptr().cast()) };
        newname[30] = 0;
        core::ffi::CStr::from_bytes_until_nul(newname).unwrap_or_default()
    }
}

impl V44<'_> {
    /// Changes a colour to the one a selected icon shows in its place
    /// (`ChangeToSelectedIconColor`).
    pub fn ChangeToSelectedIconColor(&self, cr: &mut t::ColorRegister) {
        // SAFETY: the colour is three writable bytes.
        unsafe { ChangeToSelectedIconColor(self.as_raw(), cr) };
    }
}
