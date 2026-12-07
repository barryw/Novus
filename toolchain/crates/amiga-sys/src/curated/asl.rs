// Reviewed methods of the asl.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 asl.doc Autodocs.

/// The kind of requester [`Library::AllocAslRequest`] allocates.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum RequestType {
    /// `ASL_FileRequest`: the requester is a `FileRequester`.
    File = t::ASL_FileRequest,
    /// `ASL_FontRequest`: the requester is a `FontRequester`.
    Font = t::ASL_FontRequest,
    /// `ASL_ScreenModeRequest`: the requester is a `ScreenModeRequester`.
    /// Needs asl.library V38.
    ScreenMode = t::ASL_ScreenModeRequest,
}

/// A requester from [`Library::AllocAslRequest`], freed when dropped. It is
/// shown with the raw `AslRequest` through [`Request::as_raw`], and its
/// structure is read-only.
pub struct Request<'a> {
    asl: &'a Library,
    requester: core::ptr::NonNull<core::ffi::c_void>,
    kind: RequestType,
}

impl<'a> Request<'a> {
    /// Wraps a requester obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `requester` must come from `AllocAslRequest` of this library with the
    /// type `kind`, and nothing else may free it.
    pub unsafe fn from_raw(asl: &'a Library, requester: core::ptr::NonNull<core::ffi::c_void>, kind: RequestType) -> Self {
        Self { asl, requester, kind }
    }

    /// The requester, for raw vector calls: a `FileRequester`,
    /// `FontRequester` or `ScreenModeRequester` according to [`Request::kind`].
    pub fn as_raw(&self) -> core::ptr::NonNull<core::ffi::c_void> { self.requester }

    /// The kind of requester this is.
    pub fn kind(&self) -> RequestType { self.kind }

    /// Gives up the requester without freeing it.
    pub fn into_raw(self) -> core::ptr::NonNull<core::ffi::c_void> {
        let requester = self.requester;
        core::mem::forget(self);
        requester
    }
}

impl Drop for Request<'_> {
    fn drop(&mut self) {
        // SAFETY: AllocAslRequest returned this requester, nothing else frees
        // it, and no AslRequest is running on it: that call borrows nothing
        // from a safe program.
        unsafe { FreeAslRequest(self.asl.as_raw(), self.requester.as_ptr()) };
    }
}

impl Library {
    /// Allocates a requester with default options (`AllocAslRequest` with no
    /// tags). `None` when there is no memory, when the caller is not a
    /// process, and for a screen mode requester before asl.library V38.
    /// Options are given as tags to the raw `AslRequest`. The requester is
    /// freed when dropped.
    ///
    /// ```no_run
    /// use amiga_sys::asl::RequestType;
    /// let asl = amiga_sys::Asl::open(37)?;
    /// let request = asl.AllocAslRequest(RequestType::File).ok_or("no requester")?;
    /// // SAFETY: the requester is live, no tags, called from a process.
    /// let chosen = unsafe { amiga_sys::asl::AslRequest(asl.as_raw(), request.as_raw().as_ptr(), core::ptr::null()) } != 0;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AllocAslRequest(&self, reqType: RequestType) -> Option<Request<'_>> {
        if !crate::in_process() || (reqType == RequestType::ScreenMode && self.version() < 38) {
            return None;
        }
        // SAFETY: the type is one this library version defines and a NULL tag list is allowed.
        let requester = core::ptr::NonNull::new(unsafe { AllocAslRequest(self.as_raw(), reqType as t::ULONG, core::ptr::null()) })?;
        Some(Request { asl: self, requester, kind: reqType })
    }

    /// Frees a requester (`FreeAslRequest`), as dropping it does.
    pub fn FreeAslRequest(&self, requester: Request<'_>) {
        drop(requester);
    }
}
