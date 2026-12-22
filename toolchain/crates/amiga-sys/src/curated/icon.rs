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
/// freed when dropped, or when the program ends if it is forgotten (see
/// [`crate::exit`]). The `do_` methods read its fields and the `set_do_`
/// methods change them; [`DiskObject::as_raw`] reaches the rest.
///
/// The classic way to give an icon other tool types is to point
/// `do_ToolTypes` at an array of the program's own, call `PutDiskObject`
/// and put the icon's own pointer back before `FreeDiskObject`.
/// [`DiskObject::set_do_ToolTypes`] and [`DiskObject::set_do_DefaultTool`]
/// do that: the guard owns the copies it points the icon to, and gives the
/// icon its own pointers back before it frees it.
pub struct DiskObject<'a> {
    icon: core::marker::PhantomData<&'a Library>,
    object: core::ptr::NonNull<t::DiskObject>,
    held: crate::exit::Tracked<HeldDiskObject>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for DiskObject<'_> {
    fn drop(&mut self) {}
}

/// An icon to free, listed by [`crate::exit`], with the copies the guard
/// points it to. An AppIcon takes it over (`wb::Library::AddAppIconA`).
pub(crate) struct HeldDiskObject {
    icon: Base,
    object: *mut t::DiskObject,
    /// After `set_do_ToolTypes`: the icon's own `do_ToolTypes` and the block the icon points to now.
    tool_types: Option<(*mut t::STRPTR, *mut u8)>,
    /// After `set_do_DefaultTool`: the icon's own `do_DefaultTool` and the copy, or NULL, the icon points to now.
    default_tool: Option<(t::STRPTR, *mut u8)>,
}

impl HeldDiskObject {
    /// The icon.
    pub(crate) fn object(&self) -> *mut t::DiskObject { self.object }

    /// Gives the icon its own tool types and default tool back and frees the guard's copies.
    fn restore(&mut self) {
        // SAFETY: the icon is alive and this state's alone; the pointers
        // put back are the ones it had, and after that nothing points to
        // the copies, which AllocVec made (FreeVec accepts NULL).
        unsafe {
            if let Some((own, copy)) = self.tool_types.take() {
                (*self.object).do_ToolTypes = own;
                crate::exec::FreeVec(crate::exec_base(), copy.cast());
            }
            if let Some((own, copy)) = self.default_tool.take() {
                (*self.object).do_DefaultTool = own;
                crate::exec::FreeVec(crate::exec_base(), copy.cast());
            }
        }
    }
}

impl Drop for HeldDiskObject {
    fn drop(&mut self) {
        self.restore();
        // SAFETY: icon.library allocated this icon, it points to nothing of
        // the guard's any more, and nothing else frees it.
        unsafe { FreeDiskObject(self.icon, self.object) };
    }
}

impl<'a> DiskObject<'a> {
    /// Takes over an icon a vector returned. With no memory to list it the
    /// icon is freed and the result is `None`.
    fn new(icon: &'a Library, object: core::ptr::NonNull<t::DiskObject>) -> Option<Self> {
        let state = HeldDiskObject { icon: icon.as_raw(), object: object.as_ptr(), tool_types: None, default_tool: None };
        // SAFETY: the value borrows `icon`, so it cannot outlive the
        // handle's open; an unlisted state frees the icon when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, icon.parent()) }.ok()?;
        Some(Self { icon: core::marker::PhantomData, object, held })
    }

    /// Wraps an icon obtained elsewhere, which this value then owns. With
    /// no memory to list it the icon is freed and the result is `None`.
    ///
    /// # Safety
    /// `object` must be a complete `DiskObject` allocated by this
    /// icon.library, and nothing else may free it. Its `do_ToolTypes` must
    /// be NULL or a NULL-terminated array of NUL-terminated strings and its
    /// `do_DefaultTool` NULL or a NUL-terminated string, as icon.library
    /// makes them.
    pub unsafe fn from_raw(icon: &'a Library, object: core::ptr::NonNull<t::DiskObject>) -> Option<Self> {
        Self::new(icon, object)
    }

    /// Read an icon without remapping it, so a later layout can use the
    /// intended screen. The name omits `.info`; the result frees on drop.
    pub fn read_unmapped(library: &'a V44<'_>, name: &core::ffi::CStr) -> Option<Self> {
        library.process().ok()?;
        let name = checked(Some(name)).ok()?;
        let tags = [
            t::TagItem { ti_Tag: t::ICONGETA_RemapIcon, ti_Data: 0 },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        // SAFETY: process and bounded NUL-terminated name are checked;
        // icon.library reads the terminated tags during this call.
        let object = core::ptr::NonNull::new(unsafe {
            GetIconTagList(library.as_raw(), name, tags.as_ptr())
        })?;
        DiskObject::new(library, object)
    }

    /// Whether this icon requires `LayoutIconA` on its target screen.
    pub fn is_palette_mapped(&self, icon: &V44<'_>) -> Option<bool> {
        if self.held.icon != icon.as_raw() {
            return None;
        }
        let mut mapped = 0i32;
        let tags = [
            t::TagItem { ti_Tag: t::ICONCTRLA_IsPaletteMapped,
                ti_Data: (&raw mut mapped) as u32 },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        // SAFETY: disk object and output word stay live through the call.
        (unsafe { IconControlA(icon.as_raw(), self.object.as_ptr(), tags.as_ptr()) } == 1)
            .then_some(mapped != 0)
    }

    /// The icon, for raw vector calls and for the fields that have no
    /// method. Whoever writes a pointer into the icon through it must put
    /// the icon's own back before the guard is dropped.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::DiskObject> { self.object }

    /// Gives up the icon without freeing it. Tool types and a default tool
    /// set through the guard are taken out first: the icon has its own again.
    ///
    /// # Safety
    /// Something must free the icon: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::DiskObject> {
        let (held, object) = crate::exit::take!(self, held, object);
        let mut held = held.into_inner();
        held.restore();
        core::mem::forget(held);
        object
    }

    /// The icon.library base the icon is freed with.
    pub(crate) fn base(&self) -> Base { self.held.icon }

    /// Hands the icon to an owner that frees it from then on, as an AppIcon
    /// does once Workbench has let go of it. It is no longer listed itself.
    pub(crate) fn into_held(self) -> HeldDiskObject { crate::exit::take!(self, held).into_inner() }

    fn read(&self) -> &t::DiskObject {
        // SAFETY: the icon is alive while the guard is, and nothing writes to it while the guard is borrowed.
        unsafe { self.object.as_ref() }
    }

    /// `do_Type`: what the icon stands for, `WBDISK` to `WBAPPICON`; zero
    /// for an icon that was not read from a file. See [`IconType`]. There
    /// is no method to set it: the NDK does not say what `PutDiskObject`
    /// does with an icon whose type and parts (drawer data, default tool)
    /// do not go together.
    pub fn do_Type(&self) -> t::UBYTE { self.read().do_Type }

    /// Changes a tool icon into a project icon after a default tool is set.
    /// Other icon kinds can require different accompanying data.
    pub fn set_project_type(&mut self) -> bool {
        if self.do_DefaultTool().is_none() { return false; }
        // SAFETY: the icon is exclusively borrowed and has the default tool a project requires.
        unsafe { (*self.object.as_ptr()).do_Type = t::WBPROJECT as t::UBYTE };
        true
    }

    /// `do_DefaultTool`: the program that opens a project, or for a disk
    /// the program that copies it. `None` when the icon names none.
    pub fn do_DefaultTool(&self) -> Option<&core::ffi::CStr> {
        let tool = self.read().do_DefaultTool;
        // SAFETY: NULL, a NUL-terminated string of the icon's, or the guard's copy; each lasts while the guard is borrowed.
        (!tool.is_null()).then(|| unsafe { core::ffi::CStr::from_ptr(tool.cast()) })
    }

    /// `do_ToolTypes`: the icon's tool types in order, each a whole entry
    /// such as `PUBSCREEN=Workbench`. Nothing for an icon without any.
    /// [`Library::FindToolType`] finds one by name.
    ///
    /// ```no_run
    /// let icon = amiga_sys::Icon::open(37)?;
    /// let mut object = icon.GetDiskObject(c"PROGDIR:tool").ok_or("no icon")?;
    /// // Every tool type but the one that is set anew, then that one.
    /// let mut kept: Vec<std::ffi::CString> = object.do_ToolTypes().filter(|entry| !entry.to_bytes().starts_with(b"LEFT=")).map(Into::into).collect();
    /// kept.push(c"LEFT=40".into());
    /// let entries: Vec<&core::ffi::CStr> = kept.iter().map(|entry| entry.as_c_str()).collect();
    /// if object.set_do_ToolTypes(&entries) {
    ///     icon.PutDiskObject(c"PROGDIR:tool", &object)?;
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn do_ToolTypes(&self) -> impl Iterator<Item = &core::ffi::CStr> + '_ {
        let mut next = self.read().do_ToolTypes;
        core::iter::from_fn(move || {
            // SAFETY: NULL, or a NULL-terminated array of NUL-terminated
            // strings: the icon's own, or the guard's copy. Either lasts
            // while the guard is borrowed, and the walk stops at the NULL.
            unsafe {
                if next.is_null() || (*next).is_null() {
                    return None;
                }
                let entry = core::ffi::CStr::from_ptr((*next).cast());
                next = next.add(1);
                Some(entry)
            }
        })
    }

    /// `do_CurrentX`: where the icon was snapshot in its drawer, or
    /// `NO_ICON_POSITION` for Workbench to choose.
    pub fn do_CurrentX(&self) -> t::LONG { self.read().do_CurrentX }

    /// `do_CurrentY`: see [`DiskObject::do_CurrentX`].
    pub fn do_CurrentY(&self) -> t::LONG { self.read().do_CurrentY }

    /// `do_StackSize`: the stack a tool is started with, in bytes; zero for the default.
    pub fn do_StackSize(&self) -> t::LONG { self.read().do_StackSize }

    /// Sets `do_CurrentX`: a position, or `NO_ICON_POSITION as LONG`.
    pub fn set_do_CurrentX(&mut self, x: t::LONG) {
        // SAFETY: the icon is alive and borrowed exclusively; one number is written.
        unsafe { (*self.object.as_ptr()).do_CurrentX = x };
    }

    /// Sets `do_CurrentY`: a position, or `NO_ICON_POSITION as LONG`.
    pub fn set_do_CurrentY(&mut self, y: t::LONG) {
        // SAFETY: as for `set_do_CurrentX`.
        unsafe { (*self.object.as_ptr()).do_CurrentY = y };
    }

    /// Sets `do_StackSize`. Workbench reads it when it starts the tool.
    pub fn set_do_StackSize(&mut self, size: t::LONG) {
        // SAFETY: as for `set_do_CurrentX`.
        unsafe { (*self.object.as_ptr()).do_StackSize = size };
    }

    /// Points `do_ToolTypes` at a copy of `toolTypes`, which the guard
    /// owns: what [`Library::PutDiskObject`] then writes, and
    /// [`DiskObject::do_ToolTypes`] and [`Library::FindToolType`] read. The
    /// icon's own array is put back before the icon is freed. False, with
    /// the icon as it was, without memory for the copy.
    pub fn set_do_ToolTypes(&mut self, toolTypes: &[&core::ffi::CStr]) -> bool {
        let pointers = (toolTypes.len() + 1) * size_of::<t::STRPTR>();
        let size = pointers + toolTypes.iter().map(|entry| entry.to_bytes_with_nul().len()).sum::<usize>();
        // SAFETY: AllocVec takes any size and these requirements.
        let block = unsafe { crate::exec::AllocVec(crate::exec_base(), size as t::ULONG, t::MEMF_PUBLIC | t::MEMF_CLEAR) }.cast::<u8>();
        if block.is_null() {
            return false;
        }
        let mut text = block.wrapping_add(pointers);
        for (index, entry) in toolTypes.iter().enumerate() {
            let bytes = entry.to_bytes_with_nul();
            // SAFETY: the block has room for every pointer, the NULL after
            // them (it is cleared) and every string, and AllocVec aligns it for pointers.
            unsafe {
                block.cast::<t::STRPTR>().add(index).write(text.cast());
                text.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            }
            text = text.wrapping_add(bytes.len());
        }
        // SAFETY: the icon is alive and borrowed exclusively, so nothing holds a string of the
        // array it pointed to; its own array is kept to be put back, an earlier copy is freed.
        unsafe {
            let object = self.object.as_ptr();
            let (own, old) = self.held.tool_types.unwrap_or(((*object).do_ToolTypes, core::ptr::null_mut()));
            (*object).do_ToolTypes = block.cast();
            crate::exec::FreeVec(crate::exec_base(), old.cast());
            self.held.tool_types = Some((own, block));
        }
        true
    }

    /// Points `do_DefaultTool` at a copy of `tool`, which the guard owns,
    /// or clears it for `None`: what [`Library::PutDiskObject`] then
    /// writes. The icon's own string is put back before the icon is freed.
    /// False, with the icon as it was, without memory for the copy.
    pub fn set_do_DefaultTool<'t>(&mut self, tool: impl Into<Option<&'t core::ffi::CStr>>) -> bool {
        let copy = match tool.into() {
            None => core::ptr::null_mut(),
            Some(tool) => {
                let bytes = tool.to_bytes_with_nul();
                // SAFETY: AllocVec takes any size and these requirements.
                let copy = unsafe { crate::exec::AllocVec(crate::exec_base(), bytes.len() as t::ULONG, t::MEMF_PUBLIC) }.cast::<u8>();
                if copy.is_null() {
                    return false;
                }
                // SAFETY: the block is new and has room for these bytes.
                unsafe { copy.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len()) };
                copy
            }
        };
        // SAFETY: as in `set_do_ToolTypes`.
        unsafe {
            let object = self.object.as_ptr();
            let (own, old) = self.held.default_tool.unwrap_or(((*object).do_DefaultTool, core::ptr::null_mut()));
            (*object).do_DefaultTool = copy.cast();
            crate::exec::FreeVec(crate::exec_base(), old.cast());
            self.held.default_tool = Some((own, copy));
        }
        true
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

    /// Runs `call` until it succeeds or fails with another error than
    /// `ERROR_OBJECT_IN_USE`, waiting a tenth of a second between tries, for
    /// up to two seconds.
    fn patient(&self, mut call: impl FnMut() -> bool) -> Result<(), crate::dos::Error> {
        for _ in 0..20 {
            if call() {
                return Ok(());
            }
            let error = self.failure();
            match crate::Dos::open(36) {
                Ok(dos) if error.code == t::ERROR_OBJECT_IN_USE as t::LONG => dos.Delay(5),
                _ => return Err(error),
            }
        }
        if call() { Ok(()) } else { Err(self.failure()) }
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
    /// result is dropped, or when the program ends if it is forgotten.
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
        DiskObject::new(self, object)
    }

    /// Reads the icon of the object `name` as [`Library::GetDiskObject`]
    /// does, with the same checks, and where it has none returns the default
    /// icon for its kind (`GetDiskObjectNew`).
    pub fn GetDiskObjectNew<'n>(&self, name: impl Into<Option<&'n core::ffi::CStr>>) -> Option<DiskObject<'_>> {
        self.process().ok()?;
        let name = checked(name.into()).ok()?;
        // SAFETY: the name is NUL-terminated and of a length DOS can use, or NULL, and the caller is a process.
        let object = core::ptr::NonNull::new(unsafe { GetDiskObjectNew(self.as_raw(), name) })?;
        DiskObject::new(self, object)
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
        DiskObject::new(self, object)
    }

    /// Frees an icon (`FreeDiskObject`), as dropping it does.
    pub fn FreeDiskObject(&self, diskobj: DiskObject<'_>) {
        drop(diskobj);
    }

    /// Writes an icon as the icon of the object `name`, given without
    /// `.info` (`PutDiskObject`), and tells Workbench about it. The icon is
    /// written with the tool types and default tool it has now: its own, or
    /// those given with [`DiskObject::set_do_ToolTypes`] and
    /// [`DiskObject::set_do_DefaultTool`]. A name longer than [`MAX_NAME`]
    /// is refused with `ERROR_INVALID_COMPONENT_NAME` and not passed on.
    /// A write the icon file refuses as in use is tried again for up to two
    /// seconds (see [`Library::DeleteDiskObject`]).
    pub fn PutDiskObject(&self, name: &core::ffi::CStr, diskobj: &DiskObject<'_>) -> Result<(), crate::dos::Error> {
        self.process()?;
        let name = checked(Some(name))?;
        // SAFETY: the name is NUL-terminated and of a length DOS can use, the icon is a complete one from icon.library whose tool types and default tool are its own or the guard's copies, and the caller is a process.
        self.patient(|| unsafe { PutDiskObject(self.as_raw(), name, diskobj.object.as_ptr()) } != 0)
    }

    /// Deletes the icon of the object `name`, given without `.info`
    /// (`DeleteDiskObject`), and tells Workbench about it. icon.library V47
    /// reports success when there is no such icon; V37 and V39 report
    /// `ERROR_OBJECT_NOT_FOUND`. A name longer than [`MAX_NAME`] is refused
    /// with `ERROR_INVALID_COMPONENT_NAME` and not passed on.
    ///
    /// Workbench, told of each icon written or deleted, opens the `.info`
    /// file a moment later, and other programs that watch drawers do the
    /// same; a second write or delete of that icon in that moment fails with
    /// `ERROR_OBJECT_IN_USE` (OS_DEFECTS.md). This and
    /// [`Library::PutDiskObject`] try again while that is the error, for up
    /// to two seconds, and then return it.
    pub fn DeleteDiskObject(&self, name: &core::ffi::CStr) -> Result<(), crate::dos::Error> {
        self.process()?;
        let name = checked(Some(name))?;
        // SAFETY: the name is NUL-terminated and of a length DOS can use, and the caller is a process.
        self.patient(|| unsafe { DeleteDiskObject(self.as_raw(), name) } != 0)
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
    /// Queries image dimensions with `IconControlA`. Other control tags remain
    /// available through the raw vector; zero dimensions mean no usable image.
    pub fn IconControlA(&self, diskobj: &DiskObject<'_>) -> Option<(u32, u32)> {
        let (mut width, mut height) = (0u32, 0u32);
        let tags = [
            t::TagItem { ti_Tag: t::ICONCTRLA_GetWidth, ti_Data: (&raw mut width) as u32 },
            t::TagItem { ti_Tag: t::ICONCTRLA_GetHeight, ti_Data: (&raw mut height) as u32 },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        // SAFETY: diskobj is live, both output words live through this call, and tags terminate.
        unsafe { IconControlA(self.as_raw(), diskobj.object.as_ptr(), tags.as_ptr()) };
        (width > 0 && height > 0).then_some((width, height))
    }

    /// Writes an icon with `PutIconTagList`; optionally notifies Workbench.
    /// An icon with temporary tool types or default tool keeps their owned
    /// copies live through this call.
    pub fn PutIconTagList(&self, name: &core::ffi::CStr, diskobj: &DiskObject<'_>, notify_workbench: bool) -> Result<(), crate::dos::Error> {
        self.process()?;
        let name = checked(Some(name))?;
        let mut error = 0i32;
        let tags = [
            t::TagItem { ti_Tag: t::ICONPUTA_NotifyWorkbench, ti_Data: u32::from(notify_workbench) },
            t::TagItem { ti_Tag: t::ICONA_ErrorCode, ti_Data: (&raw mut error) as u32 },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        // SAFETY: icon, name, error word, and terminated tag list remain live for the call.
        self.patient(|| {
            error = 0;
            (unsafe { PutIconTagList(self.as_raw(), name, diskobj.object.as_ptr(), tags.as_ptr()) }) != 0
        })?;
        if error == 0 { Ok(()) } else { Err(crate::dos::Error { code: error }) }
    }

    /// Changes a colour to the one a selected icon shows in its place
    /// (`ChangeToSelectedIconColor`).
    pub fn ChangeToSelectedIconColor(&self, cr: &mut t::ColorRegister) {
        // SAFETY: the colour is three writable bytes.
        unsafe { ChangeToSelectedIconColor(self.as_raw(), cr) };
    }
}
