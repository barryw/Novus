// Reviewed methods of the workbench.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 wb.doc Autodocs.

/// What happened to the object [`Library::UpdateWorkbench`] reports.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Update {
    /// `UPDATEWB_ObjectRemoved`: the object was deleted.
    Removed = t::UPDATEWB_ObjectRemoved as i32,
    /// `UPDATEWB_ObjectAdded`: the object is new or has changed.
    Added = t::UPDATEWB_ObjectAdded as i32,
}

/// The longest object name [`Library::UpdateWorkbench`] passes on. Workbench
/// appends `.info` to it, in a buffer whose size the NDK does not give. The
/// name is that of an entry of a directory, and AmigaDOS reports such a name
/// in the 108 bytes of `fib_FileName`, so an icon file's name has at most
/// 107 characters.
pub const MAX_NAME: usize = 107 - ".info".len();

impl Library {
    /// Tells Workbench that the object `name`, given without `.info`, in
    /// the directory `lock` was added, changed or removed, so that it redraws
    /// the icon (`UpdateWorkbench`). Does nothing when the caller is not a
    /// process or the name is longer than [`MAX_NAME`].
    ///
    /// ```no_run
    /// use amiga_sys::dos::Access;
    /// use amiga_sys::wb::Update;
    /// let dos = amiga_sys::Dos::open(37)?;
    /// let workbench = amiga_sys::Workbench::open(37)?;
    /// let drawer = dos.Lock(c"RAM:", Access::Read)?;
    /// workbench.UpdateWorkbench(c"Notes", &drawer, Update::Added);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn UpdateWorkbench(&self, name: &core::ffi::CStr, lock: &crate::dos::Lock<'_>, action: Update) {
        if crate::in_process() && name.to_bytes().len() <= MAX_NAME {
            // SAFETY: the name is NUL-terminated and no longer than a file name, the lock is held for the call and the action is a defined one.
            unsafe { UpdateWorkbench(self.as_raw(), name.as_ptr().cast(), lock.as_raw(), action as t::LONG) };
        }
    }
}
