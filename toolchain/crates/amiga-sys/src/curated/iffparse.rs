// Reviewed methods of the iffparse.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 iffparse.doc Autodocs.

/// Why an IFF call failed: an `IFFERR_` code from `libraries/iffparse.h`, a
/// value an entry or exit handler returned, or one of the two codes below
/// that mean the library was not called at all.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Error {
    /// The code.
    pub code: t::LONG,
}

impl Error {
    /// `IFFERR_EOF`: the end of the file was reached. Not a fault.
    pub const EOF: Self = Self { code: t::IFFERR_EOF };
    /// `IFFERR_EOC`: the parser is about to leave a chunk. Not a fault.
    pub const EOC: Self = Self { code: t::IFFERR_EOC };
    /// `IFFERR_NOSCOPE`: no valid scope for a property.
    pub const NOSCOPE: Self = Self { code: t::IFFERR_NOSCOPE };
    /// `IFFERR_NOMEM`: not enough memory.
    pub const NOMEM: Self = Self { code: t::IFFERR_NOMEM };
    /// `IFFERR_READ`: the stream could not be read.
    pub const READ: Self = Self { code: t::IFFERR_READ };
    /// `IFFERR_WRITE`: the stream could not be written.
    pub const WRITE: Self = Self { code: t::IFFERR_WRITE };
    /// `IFFERR_SEEK`: the stream could not be positioned.
    pub const SEEK: Self = Self { code: t::IFFERR_SEEK };
    /// `IFFERR_MANGLED`: the data in the file is corrupt.
    pub const MANGLED: Self = Self { code: t::IFFERR_MANGLED };
    /// `IFFERR_SYNTAX`: the file breaks the IFF syntax.
    pub const SYNTAX: Self = Self { code: t::IFFERR_SYNTAX };
    /// `IFFERR_NOTIFF`: not an IFF file.
    pub const NOTIFF: Self = Self { code: t::IFFERR_NOTIFF };
    /// `IFFERR_NOHOOK`: the handle has no stream. Also returned, without
    /// calling the library, by `OpenIFF` on a handle that neither
    /// `InitIFFasDOS` nor `InitIFFasClip` set up.
    pub const NOHOOK: Self = Self { code: t::IFFERR_NOHOOK };
    /// The call was not made, because the handle is not in the state it
    /// needs: not open, open in the other direction, or with no current chunk.
    pub const STATE: Self = Self { code: t::LONG::MIN };
    /// The call was not made, because the caller is an Exec task and a DOS
    /// stream needs a process.
    pub const NOT_A_PROCESS: Self = Self { code: t::LONG::MIN + 1 };
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if *self == Self::STATE {
            f.write_str("IFF handle is not in the state the call needs")
        } else if *self == Self::NOT_A_PROCESS {
            f.write_str("IFF DOS stream used from a task that is not a process")
        } else {
            write!(f, "IFF error {}", self.code)
        }
    }
}

impl core::error::Error for Error {}

/// The direction [`Library::OpenIFF`] opens a handle in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Mode {
    /// `IFFF_READ`
    Read = t::IFFF_READ as i32,
    /// `IFFF_WRITE`
    Write = t::IFFF_WRITE as i32,
}

/// When [`Library::ParseIFF`] returns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Control {
    /// `IFFPARSE_SCAN`: at a stop chunk, an error, or the end of the file.
    Scan = t::IFFPARSE_SCAN as i32,
    /// `IFFPARSE_STEP`: after entering each chunk and, with [`Error::EOC`],
    /// before leaving it; handlers run.
    Step = t::IFFPARSE_STEP as i32,
    /// `IFFPARSE_RAWSTEP`: as `Step`, but no handlers run.
    RawStep = t::IFFPARSE_RAWSTEP as i32,
}

/// The chunk a handle is positioned in, copied from its `ContextNode`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chunk {
    /// `cn_ID`: the chunk's identifier, such as `BODY`.
    pub id: u32,
    /// `cn_Type`: the type of the enclosing `FORM`, such as `ILBM`.
    pub type_: u32,
    /// `cn_Size`: the chunk's size in bytes.
    pub size: t::LONG,
    /// `cn_Scan`: how many of them have been read or written.
    pub scan: t::LONG,
}

/// A clipboard unit from [`Library::OpenClipboard`]: the `ClipboardHandle`
/// an `IFFHandle` reads and writes the clipboard through. It is closed
/// (`CloseClipboard`) when dropped, or when the program ends if it is
/// forgotten (see [`crate::exit`]). [`Library::InitIFFasClip`] moves it into
/// the IFF handle, which then closes it at the right moment; until then it
/// does nothing by itself. It stays in the task that opened it.
pub struct ClipboardHandle<'a> {
    library: core::marker::PhantomData<&'a Library>,
    handle: core::ptr::NonNull<t::ClipboardHandle>,
    /// The clipboard while this value owns it; none for the view of one an
    /// IFF handle owns, from [`Handle::clipboard`].
    held: Option<crate::exit::Tracked<HeldClip>>,
}

/// A clipboard handle to close: listed by [`crate::exit`], or held by the
/// IFF handle it was moved into.
struct HeldClip {
    library: Base,
    handle: *mut t::ClipboardHandle,
}

impl HeldClip {
    /// Makes both ports of the clipboard handle signal the calling task,
    /// which is what its I/O waits in and what `CloseClipboard` frees their
    /// signals in: at exit that may not be the task that opened it. False
    /// when the calling task has no signal free for that.
    fn adopt(&self) -> bool {
        // SAFETY: OpenClipboard (V39) made both PA_SIGNAL ports, on which no
        // other task waits: the handle cannot leave the task that opened it,
        // and at exit no other task runs.
        unsafe {
            crate::exec::adopt_port(&raw mut (*self.handle).cbh_CBport)
                && crate::exec::adopt_port(&raw mut (*self.handle).cbh_SatisfyPort)
        }
    }
}

impl Drop for HeldClip {
    fn drop(&mut self) {
        // With no signal free, closing would free two signals of this task's
        // own: the handle is left open instead.
        if self.adopt() {
            // SAFETY: OpenClipboard returned the handle, nothing else closes
            // it, and no open IFF handle uses it: one it was moved into
            // closes first. Its ports signal this task.
            unsafe { CloseClipboard(self.library, self.handle) };
        }
    }
}

impl<'a> ClipboardHandle<'a> {
    /// Takes over a clipboard handle obtained elsewhere. With no memory to
    /// list it, it is closed and the result is `None`.
    ///
    /// # Safety
    /// `handle` must come from `OpenClipboard` of an iffparse.library of
    /// version 39 or later, called by this task, which must be a process.
    /// Nothing else may close it, no `IFFHandle` may have it as its stream,
    /// and no I/O of the caller's may be under way on it.
    pub unsafe fn from_raw(library: &'a Library, handle: core::ptr::NonNull<t::ClipboardHandle>) -> Option<Self> {
        let state = HeldClip { library: library.as_raw(), handle: handle.as_ptr() };
        // SAFETY: the value borrows `library`; an unlisted state closes the handle when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, library.parent()) }.ok()?;
        Some(Self { library: core::marker::PhantomData, handle, held: Some(held) })
    }

    /// The `ClipboardHandle`, for raw vector calls and clipboard.device I/O
    /// on its `cbh_Req`.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::ClipboardHandle> { self.handle }

    /// Gives up the clipboard handle without closing it.
    ///
    /// # Safety
    /// Something must close the clipboard handle: nothing does at exit.
    pub unsafe fn into_raw(mut self) -> core::ptr::NonNull<t::ClipboardHandle> {
        if let Some(held) = self.held.take() {
            core::mem::forget(held.into_inner());
        }
        self.handle
    }
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and close the state under it.
impl Drop for ClipboardHandle<'_> {
    fn drop(&mut self) {}
}

/// An `IFFHandle` from [`Library::AllocIFF`], closed if open and freed when
/// dropped, or when the program ends if it is forgotten (see
/// [`crate::exit`]). It remembers whether it has a stream and how it is
/// open, and the methods that take it refuse, with [`Error::STATE`], what
/// the Autodocs do not allow in that state.
///
/// A handle on the clipboard owns its [`ClipboardHandle`]. Dropping it runs
/// `CloseIFF` if it is open, then `CloseClipboard`, then `FreeIFF`.
pub struct Handle<'a> {
    library: core::marker::PhantomData<&'a Library>,
    handle: core::ptr::NonNull<t::IFFHandle>,
    stream: bool,
    ended: t::LONG,
    /// A view of the clipboard `iff_Stream` points to, if `InitIFFasClip`
    /// gave it one: the held state owns it.
    clip: Option<ClipboardHandle<'a>>,
    held: crate::exit::Tracked<HeldIff>,
}

/// An IFF handle to close and free, with the clipboard it owns, listed by
/// [`crate::exit`].
struct HeldIff {
    library: Base,
    handle: *mut t::IFFHandle,
    /// How the handle is open, if it is.
    open: Option<Mode>,
    /// The clipboard `iff_Stream` points to, closed after the IFF context
    /// that uses it and before the handle that points to it is freed.
    clip: Option<HeldClip>,
}

impl HeldIff {
    /// Ends the read or write (`CloseIFF`) if the handle is open. The one
    /// way the handle is closed, by [`Library::CloseIFF`] and when dropped.
    fn close(&mut self) {
        if self.open.take().is_some() {
            // SAFETY: OpenIFF opened the handle and its stream is still valid.
            unsafe { CloseIFF(self.library, self.handle) };
        }
    }
}

impl Drop for HeldIff {
    fn drop(&mut self) {
        // Closing a handle on the clipboard writes to the clipboard and waits
        // for the reply at its port, which must signal this task. With no
        // signal free for that, the handle is left as it is rather than
        // waited on forever.
        if !self.clip.as_ref().is_none_or(HeldClip::adopt) {
            // The clipboard is left open too, under the handle that uses it.
            core::mem::forget(self.clip.take());
            return;
        }
        self.close();
        drop(self.clip.take());
        // SAFETY: AllocIFF returned the handle, nothing else frees it, and it
        // is closed, as FreeIFF requires. Any task may free it.
        unsafe { FreeIFF(self.library, self.handle) };
    }
}

impl<'a> Handle<'a> {
    /// Takes over a handle obtained elsewhere. With no memory to list it, it
    /// is freed and the result is `None`.
    ///
    /// # Safety
    /// `handle` must come from `AllocIFF`, be freed by nothing else, and not
    /// be open. It must have a stream (`InitIFF`, `InitIFFasDOS` with
    /// `iff_Stream` set, or `InitIFFasClip` likewise) whose hook, file or
    /// clipboard handle stays valid while this value lives; if the stream
    /// calls DOS, the caller must be a process.
    pub unsafe fn from_raw(library: &'a Library, handle: core::ptr::NonNull<t::IFFHandle>) -> Option<Self> {
        Self::own(library, handle, true)
    }

    /// Lists a handle that is not open; with no memory for that, frees it.
    fn own(library: &'a Library, handle: core::ptr::NonNull<t::IFFHandle>, stream: bool) -> Option<Self> {
        let state = HeldIff { library: library.as_raw(), handle: handle.as_ptr(), open: None, clip: None };
        // SAFETY: the value borrows `library`; an unlisted state frees the handle when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, library.parent()) }.ok()?;
        Some(Self { library: core::marker::PhantomData, handle, stream, ended: 0, clip: None, held })
    }

    /// The `IFFHandle`, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::IFFHandle> { self.handle }

    /// The clipboard this handle reads and writes, if
    /// [`Library::InitIFFasClip`] gave it one.
    pub fn clipboard(&self) -> Option<&ClipboardHandle<'a>> { self.clip.as_ref() }

    /// Gives up the handle without closing or freeing it. A clipboard it
    /// owns is given up with it, still open and still its `iff_Stream`:
    /// close the handle, then that `ClipboardHandle`, then free the handle.
    ///
    /// # Safety
    /// Something must do that: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::IFFHandle> {
        let this = core::mem::ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so its state is moved out once;
        // forgetting it forgets the clipboard it holds.
        core::mem::forget(unsafe { core::ptr::read(&this.held) }.into_inner());
        this.handle
    }

    /// How the handle is open, if it is.
    pub fn mode(&self) -> Option<Mode> { self.held.open }
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows, its stream among them, alive until
// it is dropped, so neither can go first and leave the state without it.
impl Drop for Handle<'_> {
    fn drop(&mut self) {}
}

/// The chunks [`Library::FindCollection`] found, most recent first.
pub struct Collection<'h> {
    item: *const t::CollectionItem,
    handle: core::marker::PhantomData<&'h ()>,
}

impl<'h> Iterator for Collection<'h> {
    type Item = &'h [u8];

    fn next(&mut self) -> Option<&'h [u8]> {
        // SAFETY: the item belongs to a context of the handle borrowed for
        // 'h, and no context is left while that borrow lasts.
        let item = unsafe { self.item.as_ref() }?;
        self.item = item.ci_Next;
        // SAFETY: as above; the library stored `ci_Size` bytes at `ci_Data`.
        Some(unsafe { stored(item.ci_Data, item.ci_Size) })
    }
}

/// The bytes the parser stored for a property or collection chunk.
///
/// # Safety
/// `data` and `size` come from a `StoredProperty` or `CollectionItem` that
/// stays valid for `'h`.
unsafe fn stored<'h>(data: t::APTR, size: t::LONG) -> &'h [u8] {
    if data.is_null() || size <= 0 {
        return &[];
    }
    // SAFETY: the caller's guarantee.
    unsafe { core::slice::from_raw_parts(data.cast::<u8>(), size as usize) }
}

fn checked(code: t::LONG) -> Result<(), Error> {
    if code == 0 { Ok(()) } else { Err(Error { code }) }
}

impl Library {
    /// True when the handle is positioned in a chunk.
    fn in_chunk(&self, iff: &Handle<'_>) -> bool {
        // SAFETY: the handle is allocated; CurrentChunk returns NULL when there is no chunk.
        !unsafe { CurrentChunk(self.as_raw(), iff.handle.as_ptr()) }.is_null()
    }

    /// Declares the chunks of `pairs` with one of the `...Chunk` vectors.
    fn declare(&self, iff: &mut Handle<'_>, pairs: &[[u32; 2]], vector: unsafe fn(Base, *mut t::IFFHandle, t::LONG, t::LONG) -> t::LONG) -> Result<(), Error> {
        for [type_, id] in pairs {
            // SAFETY: the handle is allocated; it need not be open.
            checked(unsafe { vector(self.as_raw(), iff.handle.as_ptr(), *type_ as t::LONG, *id as t::LONG) })?;
        }
        Ok(())
    }

    /// Allocates an `IFFHandle` (`AllocIFF`); `None` when memory is short.
    /// The handle is closed if open and freed when the result is dropped.
    ///
    /// ```no_run
    /// use amiga_sys::dos::OpenMode;
    /// use amiga_sys::iffparse::{Control, Mode};
    /// let (ilbm, bmhd, body) = (u32::from_be_bytes(*b"ILBM"), u32::from_be_bytes(*b"BMHD"), u32::from_be_bytes(*b"BODY"));
    /// let dos = amiga_sys::Dos::open(37)?;
    /// let iffparse = amiga_sys::Iffparse::open(37)?;
    /// // The file is declared first: it must outlive the handle that reads it.
    /// let file = dos.Open(c"picture.iff", OpenMode::Old)?;
    /// let mut iff = iffparse.AllocIFF().ok_or("no memory")?;
    /// iffparse.InitIFFasDOS(&mut iff, &file)?;
    /// iffparse.OpenIFF(&mut iff, Mode::Read)?;
    /// iffparse.PropChunk(&mut iff, ilbm, bmhd)?;
    /// iffparse.StopChunk(&mut iff, ilbm, body)?;
    /// iffparse.ParseIFF(&mut iff, Control::Scan)?;
    /// let header = iffparse.FindProp(&iff, ilbm, bmhd).ok_or("no BMHD")?;
    /// let mut pixels = [0u8; 1024];
    /// let read = iffparse.ReadChunkBytes(&iff, &mut pixels)?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AllocIFF(&self) -> Option<Handle<'_>> {
        // SAFETY: AllocIFF takes no arguments.
        let handle = core::ptr::NonNull::new(unsafe { AllocIFF(self.as_raw()) })?;
        Handle::own(self, handle, false)
    }

    /// Closes the handle if it is open and frees it (`FreeIFF`), as dropping
    /// it does.
    pub fn FreeIFF(&self, iff: Handle<'_>) {
        drop(iff);
    }

    /// Makes an open file the handle's stream (`InitIFFasDOS`, with
    /// `iff_Stream` set to the file). The file stays borrowed for as long as
    /// the handle lives, so it cannot be closed first. Fails with
    /// [`Error::STATE`] if the handle is open and [`Error::NOT_A_PROCESS`]
    /// if the caller is not a process. A clipboard the handle owned is closed.
    pub fn InitIFFasDOS<'a>(&self, iff: &mut Handle<'a>, file: &'a crate::dos::File<'_>) -> Result<(), Error> {
        if iff.held.open.is_some() {
            return Err(Error::STATE);
        }
        if !crate::in_process() {
            return Err(Error::NOT_A_PROCESS);
        }
        // SAFETY: the handle is allocated and closed; the file is open and
        // outlives the handle; the handle cannot leave this process.
        unsafe {
            (*iff.handle.as_ptr()).iff_Stream = file.as_raw().0 as t::ULONG;
            InitIFFasDOS(self.as_raw(), iff.handle.as_ptr());
        }
        iff.stream = true;
        // The handle is closed and no longer points to the clipboard.
        iff.clip = None;
        iff.held.clip = None;
        Ok(())
    }

    /// Opens a unit of clipboard.device (`OpenClipboard`), normally
    /// `PRIMARY_CLIP`, which is 0. The result is closed when dropped; give it
    /// to an IFF handle with [`Library::InitIFFasClip`].
    ///
    /// `None` when the device cannot be opened (it is loaded from `DEVS:`),
    /// when the caller is not a process, without memory to list the result,
    /// and before iffparse.library V39,
    /// whose `OpenClipboard` damages the task when the device does not open
    /// and leaves the handle's ports uninitialised. The NDK does not give the
    /// range of unit numbers: this method takes 0 to 255, and the raw vector
    /// any `LONG`.
    ///
    /// Text is copied to the clipboard as a `FORM FTXT` with a `CHRS` chunk:
    ///
    /// ```no_run
    /// use amiga_sys::iffparse::Mode;
    /// use amiga_sys::types::PRIMARY_CLIP;
    /// let (form, ftxt, chrs) = (u32::from_be_bytes(*b"FORM"), u32::from_be_bytes(*b"FTXT"), u32::from_be_bytes(*b"CHRS"));
    /// let iffparse = amiga_sys::Iffparse::open(39)?;
    /// let clipboard = iffparse.OpenClipboard(PRIMARY_CLIP as u8).ok_or("no clipboard")?;
    /// let mut iff = iffparse.AllocIFF().ok_or("no memory")?;
    /// iffparse.InitIFFasClip(&mut iff, clipboard)?;
    /// iffparse.OpenIFF(&mut iff, Mode::Write)?;
    /// iffparse.PushChunk(&mut iff, ftxt, form, None)?;
    /// iffparse.PushChunk(&mut iff, 0, chrs, None)?;
    /// iffparse.WriteChunkBytes(&iff, b"Hello")?;
    /// iffparse.PopChunk(&mut iff)?;
    /// iffparse.PopChunk(&mut iff)?;
    /// // The clip is posted here; dropping the handle would do the same.
    /// iffparse.CloseIFF(&mut iff);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn OpenClipboard(&self, unitNumber: u8) -> Option<ClipboardHandle<'_>> {
        if self.version() < 39 || !crate::in_process() {
            return None;
        }
        // SAFETY: from V39 the vector fails cleanly when the device does not
        // open, and the caller is a process, which loading a device needs.
        let handle = core::ptr::NonNull::new(unsafe { OpenClipboard(self.as_raw(), t::LONG::from(unitNumber)) })?;
        // SAFETY: V39 opened the handle for this process just now.
        unsafe { ClipboardHandle::from_raw(self, handle) }
    }

    /// Closes a clipboard unit (`CloseClipboard`), as dropping it does.
    pub fn CloseClipboard(&self, clipHandle: ClipboardHandle<'_>) {
        drop(clipHandle);
    }

    /// Makes a clipboard unit the handle's stream (`InitIFFasClip`, with
    /// `iff_Stream` set to the `ClipboardHandle`). The handle owns the
    /// clipboard from here on, so nothing else can do I/O on it between
    /// `OpenIFF` and `CloseIFF`, and closes it when it is dropped or given
    /// another stream. `OpenIFF`, `PushChunk`, `WriteChunkBytes`, `PopChunk`,
    /// `ParseIFF`, `ReadChunkBytes` and `CloseIFF` then work as on a file;
    /// what was written reaches the clipboard at `CloseIFF`. The handle can
    /// be opened again, for instance to read after writing.
    ///
    /// Fails with [`Error::STATE`] if the handle is open; the clipboard
    /// handle is then closed.
    pub fn InitIFFasClip<'a>(&self, iff: &mut Handle<'a>, mut clipHandle: ClipboardHandle<'a>) -> Result<(), Error> {
        if iff.held.open.is_some() {
            return Err(Error::STATE);
        }
        // SAFETY: the handle is allocated and closed; the clipboard handle is
        // open, belongs to this task, and is owned by the handle from here
        // until the handle is closed for the last time.
        unsafe {
            (*iff.handle.as_ptr()).iff_Stream = clipHandle.handle.as_ptr() as t::ULONG;
            InitIFFasClip(self.as_raw(), iff.handle.as_ptr());
        }
        iff.stream = true;
        // The IFF handle's state takes the clipboard's over, so that the two
        // are given back in one, in the right order. A clipboard the handle
        // owned before is closed here.
        iff.held.clip = clipHandle.held.take().map(crate::exit::Tracked::into_inner);
        iff.clip = Some(clipHandle);
        Ok(())
    }

    /// Starts reading or writing an IFF file on the handle's stream
    /// (`OpenIFF`). Fails with [`Error::NOHOOK`] if the handle has no stream
    /// and [`Error::STATE`] if it is already open.
    pub fn OpenIFF(&self, iff: &mut Handle<'_>, rwMode: Mode) -> Result<(), Error> {
        if !iff.stream {
            return Err(Error::NOHOOK);
        }
        if iff.held.open.is_some() {
            return Err(Error::STATE);
        }
        // SAFETY: the handle is allocated, closed, and has a stream that outlives it.
        checked(unsafe { OpenIFF(self.as_raw(), iff.handle.as_ptr(), rwMode as t::LONG) })?;
        iff.held.open = Some(rwMode);
        iff.ended = 0;
        Ok(())
    }

    /// Ends the read or write (`CloseIFF`); the handle can be opened again.
    /// Does nothing if the handle is not open.
    pub fn CloseIFF(&self, iff: &mut Handle<'_>) {
        iff.held.close();
    }

    /// Parses on (`ParseIFF`) until `control` says to return. `Ok` means a
    /// stop chunk was reached or, when stepping, a chunk was entered.
    /// [`Error::EOC`] and [`Error::EOF`] are the ordinary ends of a chunk and
    /// of the file. Once it has returned any error but `EOC` it returns the
    /// same error again without parsing, until the handle is reopened.
    /// Fails with [`Error::STATE`] unless the handle is open for reading.
    /// Slices from `FindProp` and `FindCollection` end here: parsing can
    /// leave the context they belong to.
    pub fn ParseIFF(&self, iff: &mut Handle<'_>, control: Control) -> Result<(), Error> {
        if iff.mode() != Some(Mode::Read) {
            return Err(Error::STATE);
        }
        if iff.ended == 0 {
            // SAFETY: the handle is open for reading and its stream is valid.
            let code = unsafe { ParseIFF(self.as_raw(), iff.handle.as_ptr(), control as t::LONG) };
            if code == 0 || code == t::IFFERR_EOC {
                return checked(code);
            }
            iff.ended = code;
        }
        checked(iff.ended)
    }

    /// Reads from the current chunk (`ReadChunkBytes`). Returns how many
    /// bytes were read: fewer than `buf.len()` at the end of the chunk.
    /// Fails with [`Error::STATE`] unless the handle is open for reading and
    /// in a chunk.
    pub fn ReadChunkBytes(&self, iff: &Handle<'_>, buf: &mut [u8]) -> Result<usize, Error> {
        if iff.mode() != Some(Mode::Read) || !self.in_chunk(iff) {
            return Err(Error::STATE);
        }
        let length = buf.len().min(i32::MAX as usize) as t::LONG;
        // SAFETY: the buffer is writable for `length` bytes; the handle is
        // open for reading, in a chunk, and its stream is valid.
        let read = unsafe { ReadChunkBytes(self.as_raw(), iff.handle.as_ptr(), buf.as_mut_ptr().cast(), length) };
        if read < 0 { Err(Error { code: read }) } else { Ok(read as usize) }
    }

    /// Writes into the current chunk (`WriteChunkBytes`). Returns how many
    /// bytes were written: fewer than `buf.len()` when the chunk was pushed
    /// with a size and is full. Fails with [`Error::STATE`] unless the handle
    /// is open for writing and in a chunk.
    pub fn WriteChunkBytes(&self, iff: &Handle<'_>, buf: &[u8]) -> Result<usize, Error> {
        if iff.mode() != Some(Mode::Write) || !self.in_chunk(iff) {
            return Err(Error::STATE);
        }
        let length = buf.len().min(i32::MAX as usize) as t::LONG;
        // SAFETY: the bytes are readable for `length` bytes; the handle is
        // open for writing, in a chunk, and its stream is valid.
        let written = unsafe { WriteChunkBytes(self.as_raw(), iff.handle.as_ptr(), buf.as_ptr().cast(), length) };
        if written < 0 { Err(Error { code: written }) } else { Ok(written as usize) }
    }

    /// Starts a chunk in a file being written (`PushChunk`). `type_` is used
    /// for `FORM`, `LIST`, `CAT ` and `PROP` chunks and ignored for the
    /// chunks inside them. With a `size` the chunk holds exactly that many
    /// bytes; with `None` (`IFFSIZE_UNKNOWN`) it grows as it is written.
    /// Fails with [`Error::STATE`] unless the handle is open for writing;
    /// use the raw vector to push while reading.
    pub fn PushChunk(&self, iff: &mut Handle<'_>, type_: u32, id: u32, size: Option<u32>) -> Result<(), Error> {
        if iff.mode() != Some(Mode::Write) {
            return Err(Error::STATE);
        }
        let size = size.map_or(t::IFFSIZE_UNKNOWN, |size| size.min(i32::MAX as u32) as t::LONG);
        // SAFETY: the handle is open for writing and its stream is valid.
        checked(unsafe { PushChunk(self.as_raw(), iff.handle.as_ptr(), type_ as t::LONG, id as t::LONG, size) })
    }

    /// Ends the current chunk of a file being written (`PopChunk`). Fails
    /// with [`Error::STATE`] unless the handle is open for writing and in a
    /// chunk; use the raw vector to pop while reading.
    pub fn PopChunk(&self, iff: &mut Handle<'_>) -> Result<(), Error> {
        if iff.mode() != Some(Mode::Write) || !self.in_chunk(iff) {
            return Err(Error::STATE);
        }
        // SAFETY: the handle is open for writing, in a chunk, and its stream is valid.
        checked(unsafe { PopChunk(self.as_raw(), iff.handle.as_ptr()) })
    }

    /// Has the parser store chunks `id` of forms `type_` as it meets them
    /// (`PropChunk`), for [`Library::FindProp`]. The handle need not be open.
    pub fn PropChunk(&self, iff: &mut Handle<'_>, type_: u32, id: u32) -> Result<(), Error> {
        self.declare(iff, &[[type_, id]], PropChunk)
    }

    /// `PropChunk` for each `[type, id]` pair (`PropChunks`).
    pub fn PropChunks(&self, iff: &mut Handle<'_>, propArray: &[[u32; 2]]) -> Result<(), Error> {
        self.declare(iff, propArray, PropChunk)
    }

    /// Has `ParseIFF` return, in `Control::Scan`, when it enters a chunk
    /// `id` of a form `type_` (`StopChunk`). The handle need not be open.
    pub fn StopChunk(&self, iff: &mut Handle<'_>, type_: u32, id: u32) -> Result<(), Error> {
        self.declare(iff, &[[type_, id]], StopChunk)
    }

    /// `StopChunk` for each `[type, id]` pair (`StopChunks`).
    pub fn StopChunks(&self, iff: &mut Handle<'_>, propArray: &[[u32; 2]]) -> Result<(), Error> {
        self.declare(iff, propArray, StopChunk)
    }

    /// Has the parser store every chunk `id` of forms `type_` it meets
    /// (`CollectionChunk`), for [`Library::FindCollection`]. The handle need
    /// not be open.
    pub fn CollectionChunk(&self, iff: &mut Handle<'_>, type_: u32, id: u32) -> Result<(), Error> {
        self.declare(iff, &[[type_, id]], CollectionChunk)
    }

    /// `CollectionChunk` for each `[type, id]` pair (`CollectionChunks`).
    pub fn CollectionChunks(&self, iff: &mut Handle<'_>, propArray: &[[u32; 2]]) -> Result<(), Error> {
        self.declare(iff, propArray, CollectionChunk)
    }

    /// Has `ParseIFF` return [`Error::EOC`], in `Control::Scan`, when it is
    /// about to leave a chunk `id` of a form `type_` (`StopOnExit`). The
    /// handle need not be open.
    pub fn StopOnExit(&self, iff: &mut Handle<'_>, type_: u32, id: u32) -> Result<(), Error> {
        self.declare(iff, &[[type_, id]], StopOnExit)
    }

    /// The contents of the property chunk declared with `PropChunk` that is
    /// valid where the parser stands (`FindProp`); `None` if none was met,
    /// or the handle is not open. The slice borrows the handle, so it ends
    /// before the next call that can leave its context.
    pub fn FindProp<'h>(&self, iff: &'h Handle<'_>, type_: u32, id: u32) -> Option<&'h [u8]> {
        iff.mode()?;
        // SAFETY: the handle is open.
        let property = core::ptr::NonNull::new(unsafe { FindProp(self.as_raw(), iff.handle.as_ptr(), type_ as t::LONG, id as t::LONG) })?;
        // SAFETY: the property and its data stay valid until its context is
        // left, which takes a call that borrows the handle mutably.
        Some(unsafe { stored(property.as_ref().sp_Data, property.as_ref().sp_Size) })
    }

    /// The chunks declared with `CollectionChunk` met so far and valid where
    /// the parser stands, most recent first (`FindCollection`). Empty if
    /// none was met or the handle is not open. The slices borrow the handle
    /// as those of `FindProp` do.
    pub fn FindCollection<'h>(&self, iff: &'h Handle<'_>, type_: u32, id: u32) -> Collection<'h> {
        let item = if iff.mode().is_some() {
            // SAFETY: the handle is open.
            unsafe { FindCollection(self.as_raw(), iff.handle.as_ptr(), type_ as t::LONG, id as t::LONG) }
        } else {
            core::ptr::null_mut()
        };
        Collection { item, handle: core::marker::PhantomData }
    }

    /// The chunk the handle is positioned in (`CurrentChunk`), if any.
    pub fn CurrentChunk(&self, iff: &Handle<'_>) -> Option<Chunk> {
        // SAFETY: the handle is allocated; the node is read before any other call.
        let node = unsafe { CurrentChunk(self.as_raw(), iff.handle.as_ptr()).as_ref() }?;
        Some(Chunk { id: node.cn_ID as u32, type_: node.cn_Type as u32, size: node.cn_Size, scan: node.cn_Scan })
    }

    /// Writes an identifier as text into `buf` (`IDtoStr`) and returns it.
    pub fn IDtoStr<'b>(&self, id: u32, buf: &'b mut [u8; 5]) -> &'b core::ffi::CStr {
        // SAFETY: IDtoStr writes four characters and a NUL: five bytes.
        unsafe { IDtoStr(self.as_raw(), id as t::LONG, buf.as_mut_ptr()) };
        let text: &'b [u8; 5] = buf;
        core::ffi::CStr::from_bytes_until_nul(text).unwrap_or(c"")
    }
}
