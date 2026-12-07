// Reviewed methods of the dos.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 dos.doc Autodocs.

/// An AmigaDOS error code, as `IoErr` reports it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Error {
    /// The `ERROR_` code from `dos/dos.h`, or [`Error::NOT_A_PROCESS`].
    pub code: t::LONG,
}

impl Error {
    /// The caller is an Exec task, not a DOS process: it has no message port
    /// for AmigaDOS to answer on, and the call was not made.
    pub const NOT_A_PROCESS: Self = Self { code: -1 };

    /// The process has no input or output stream the call reads or writes,
    /// as when it was started from Workbench, and the call was not made.
    pub const NO_STREAM: Self = Self { code: -2 };
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if *self == Self::NOT_A_PROCESS {
            f.write_str("AmigaDOS called from a task that is not a process")
        } else if *self == Self::NO_STREAM {
            f.write_str("the process has no input or output stream")
        } else {
            write!(f, "AmigaDOS error {}", self.code)
        }
    }
}

impl core::error::Error for Error {}

/// How [`Library::Open`] opens a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum OpenMode {
    /// `MODE_OLDFILE`: an existing file, positioned at its start.
    Old = t::MODE_OLDFILE as i32,
    /// `MODE_NEWFILE`: a new file, replacing any that exists.
    New = t::MODE_NEWFILE as i32,
    /// `MODE_READWRITE`: an existing file or a new one, kept if it exists.
    ReadWrite = t::MODE_READWRITE as i32,
}

/// What [`Library::Lock`] asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Access {
    /// `ACCESS_READ`: a shared lock.
    Read = t::ACCESS_READ,
    /// `ACCESS_WRITE`: an exclusive lock.
    Write = t::ACCESS_WRITE,
}

/// Where a [`Library::Seek`] position is measured from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum SeekFrom {
    /// `OFFSET_BEGINNING`
    Beginning = t::OFFSET_BEGINNING,
    /// `OFFSET_CURRENT`
    Current = t::OFFSET_CURRENT as i32,
    /// `OFFSET_END`
    End = t::OFFSET_END as i32,
}

/// A console's input mode, for [`Library::SetMode`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum ConsoleMode {
    /// Lines are edited by the console and delivered at Return.
    Cooked = 0,
    /// Each key is delivered at once and is not echoed.
    Raw = 1,
}

/// An open file. One returned by [`Library::Open`] is closed when dropped;
/// one returned by [`Library::Input`] or [`Library::Output`] belongs to the
/// process and is left open.
pub struct File<'a> {
    dos: &'a Library,
    handle: t::BPTR,
    owned: bool,
}

impl<'a> File<'a> {
    /// Wraps a file handle obtained elsewhere.
    ///
    /// # Safety
    /// `handle` must be an open file handle that stays open while the `File`
    /// is used. With `owned`, nothing else may close it.
    pub unsafe fn from_raw(dos: &'a Library, handle: t::BPTR, owned: bool) -> Self {
        Self { dos, handle, owned }
    }

    /// The file handle, for raw vector calls.
    pub fn as_raw(&self) -> t::BPTR { self.handle }

    /// Gives up the handle without closing it.
    pub fn into_raw(self) -> t::BPTR {
        let handle = self.handle;
        core::mem::forget(self);
        handle
    }
}

impl Drop for File<'_> {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: Open returned this handle and nothing else closes it.
            unsafe { Close(self.dos.as_raw(), self.handle) };
        }
    }
}

/// A lock on a file or directory, released when dropped.
pub struct Lock<'a> {
    dos: &'a Library,
    lock: t::BPTR,
}

impl<'a> Lock<'a> {
    /// Wraps a lock obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `lock` must be a lock nothing else releases.
    pub unsafe fn from_raw(dos: &'a Library, lock: t::BPTR) -> Self { Self { dos, lock } }

    /// The lock, for raw vector calls.
    pub fn as_raw(&self) -> t::BPTR { self.lock }

    /// Gives up the lock without releasing it.
    pub fn into_raw(self) -> t::BPTR {
        let lock = self.lock;
        core::mem::forget(self);
        lock
    }
}

impl Drop for Lock<'_> {
    fn drop(&mut self) {
        // SAFETY: Lock returned this lock and nothing else releases it.
        unsafe { UnLock(self.dos.as_raw(), self.lock) };
    }
}

impl Library {
    /// The calling process, or the reason DOS cannot be called.
    fn process(&self) -> Result<(), Error> {
        if crate::in_process() { Ok(()) } else { Err(Error::NOT_A_PROCESS) }
    }

    /// The error of the last failed call, taken from the process.
    fn failure(&self) -> Error {
        // SAFETY: only called after `process` succeeded.
        Error { code: unsafe { IoErr(self.as_raw()) } }
    }

    /// The process's input file handle (`Input`), if it has one. It is not
    /// closed when dropped.
    ///
    /// ```no_run
    /// let dos = amiga_sys::Dos::open(37)?;
    /// if let Some(input) = dos.Input() {
    ///     let mut line = [0u8; 80];
    ///     let read = dos.Read(&input, &mut line)?;
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn Input(&self) -> Option<File<'_>> {
        self.process().ok()?;
        // SAFETY: the caller is a process; its input handle outlives the call.
        let handle = unsafe { Input(self.as_raw()) };
        (!handle.is_null()).then_some(File { dos: self, handle, owned: false })
    }

    /// The process's output file handle (`Output`), if it has one. It is not
    /// closed when dropped.
    pub fn Output(&self) -> Option<File<'_>> {
        self.process().ok()?;
        // SAFETY: the caller is a process; its output handle outlives the call.
        let handle = unsafe { Output(self.as_raw()) };
        (!handle.is_null()).then_some(File { dos: self, handle, owned: false })
    }

    /// Opens a file (`Open`). The file is closed when the result is dropped;
    /// call [`Library::Close`] to learn whether closing succeeded.
    ///
    /// ```no_run
    /// use amiga_sys::dos::OpenMode;
    /// let dos = amiga_sys::Dos::open(37)?;
    /// let file = dos.Open(c"S:Startup-Sequence", OpenMode::Old)?;
    /// let mut start = [0u8; 64];
    /// let read = dos.Read(&file, &mut start)?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn Open(&self, name: &core::ffi::CStr, mode: OpenMode) -> Result<File<'_>, Error> {
        self.process()?;
        // SAFETY: the name is NUL-terminated and the caller is a process.
        let handle = unsafe { Open(self.as_raw(), name.as_ptr().cast(), mode as t::LONG) };
        if handle.is_null() { Err(self.failure()) } else { Ok(File { dos: self, handle, owned: true }) }
    }

    /// Closes a file (`Close`) and reports whether buffered data was written.
    /// A file the process owns, from `Input` or `Output`, is left open.
    pub fn Close(&self, file: File<'_>) -> Result<(), Error> {
        if !file.owned {
            return Ok(());
        }
        // SAFETY: Open returned the handle; into_raw stops the drop closing it again.
        if unsafe { Close(self.as_raw(), file.into_raw()) } != 0 { Ok(()) } else { Err(self.failure()) }
    }

    /// Reads up to `buffer.len()` bytes (`Read`). Returns how many were read;
    /// zero at the end of the file.
    pub fn Read(&self, file: &File<'_>, buffer: &mut [u8]) -> Result<usize, Error> {
        self.process()?;
        let length = buffer.len().min(i32::MAX as usize) as t::LONG;
        // SAFETY: the buffer is writable for `length` bytes and the file is open.
        let read = unsafe { Read(self.as_raw(), file.handle, buffer.as_mut_ptr().cast(), length) };
        if read < 0 { Err(self.failure()) } else { Ok(read as usize) }
    }

    /// Writes bytes (`Write`). Returns how many were written.
    pub fn Write(&self, file: &File<'_>, bytes: &[u8]) -> Result<usize, Error> {
        self.process()?;
        let length = bytes.len().min(i32::MAX as usize) as t::LONG;
        // SAFETY: the bytes are readable for `length` bytes and the file is open.
        let written = unsafe { Write(self.as_raw(), file.handle, bytes.as_ptr().cast(), length) };
        if written < 0 { Err(self.failure()) } else { Ok(written as usize) }
    }

    /// Moves the file position (`Seek`). Returns the position before the move.
    /// A seek to before the start or beyond the end of the file fails. The
    /// V36 and V37 ROM filing system returns a position and not -1 for a
    /// seek that failed, and a console returns zero for every seek; both
    /// leave an error code where a seek that worked leaves zero, so the
    /// result is taken as a failure whenever `IoErr` is not zero after it.
    /// The RAM disk of AmigaOS 3.2.2 accepts a relative seek to before the
    /// start and leaves the position negative, so the position is read
    /// back after every seek that moved it; a negative one is put back
    /// where it was and reported as `ERROR_SEEK_ERROR`.
    pub fn Seek(&self, file: &File<'_>, position: t::LONG, from: SeekFrom) -> Result<t::LONG, Error> {
        self.handled(file)?;
        // SAFETY: the file is open with a handler and the caller is a process.
        let seek = |position, from| unsafe {
            SetIoErr(self.as_raw(), 0);
            Seek(self.as_raw(), file.handle, position, from)
        };
        let previous = seek(position, from as t::LONG);
        let failure = self.failure();
        if previous < 0 || failure.code != 0 {
            return Err(failure);
        }
        // A seek that cannot have moved the position needs no second look.
        let stayed = position == 0 && matches!(from, SeekFrom::Current);
        if !stayed && seek(0, SeekFrom::Current as t::LONG) < 0 && self.failure().code == 0 {
            seek(previous, SeekFrom::Beginning as t::LONG);
            return Err(Error { code: t::ERROR_SEEK_ERROR as t::LONG });
        }
        Ok(previous)
    }

    /// The error code of the process's last failed DOS call (`IoErr`); zero
    /// when the caller is not a process.
    pub fn IoErr(&self) -> t::LONG {
        // SAFETY: the caller is a process.
        if crate::in_process() { unsafe { IoErr(self.as_raw()) } } else { 0 }
    }

    /// Waits for `ticks` fiftieths of a second (`Delay`). Returns at once,
    /// without calling, for zero and when the caller is not a process.
    pub fn Delay(&self, ticks: u32) {
        if ticks != 0 && crate::in_process() {
            // SAFETY: the caller is a process and the delay is not zero.
            unsafe { Delay(self.as_raw(), ticks.min(i32::MAX as u32) as t::LONG) };
        }
    }

    /// True when a character can be read from an interactive file within
    /// `micros` microseconds (`WaitForChar`). The vector is only valid for
    /// a console or another virtual terminal: for a file that
    /// [`Library::IsInteractive`] says is not one the result is false at
    /// once, without calling.
    pub fn WaitForChar(&self, file: &File<'_>, micros: u32) -> bool {
        // SAFETY: the caller is a process and the file is open, with a handler, and interactive.
        self.handled(file).is_ok() && self.IsInteractive(file) && unsafe { WaitForChar(self.as_raw(), file.handle, micros.min(i32::MAX as u32) as t::LONG) } != 0
    }

    /// True when the file is a console or another interactive stream
    /// (`IsInteractive`).
    pub fn IsInteractive(&self, file: &File<'_>) -> bool {
        // SAFETY: the caller is a process and the file is open.
        crate::in_process() && unsafe { IsInteractive(self.as_raw(), file.handle) } != 0
    }

    /// Sets a console's input mode (`SetMode`). The mode belongs to the
    /// console, not the program: whoever sets `Raw` must set `Cooked` again
    /// before exiting. Returns false if the file is not a console.
    pub fn SetMode(&self, file: &File<'_>, mode: ConsoleMode) -> bool {
        // SAFETY: the caller is a process and the file is open with a handler.
        self.handled(file).is_ok() && unsafe { SetMode(self.as_raw(), file.handle, mode as t::LONG) } != 0
    }

    /// Locks a file or directory (`Lock`). The lock is released when the
    /// result is dropped.
    pub fn Lock(&self, name: &core::ffi::CStr, access: Access) -> Result<Lock<'_>, Error> {
        self.process()?;
        // SAFETY: the name is NUL-terminated and the caller is a process.
        let lock = unsafe { Lock(self.as_raw(), name.as_ptr().cast(), access as t::LONG) };
        if lock.is_null() { Err(self.failure()) } else { Ok(Lock { dos: self, lock }) }
    }

    /// Releases a lock (`UnLock`), as dropping it does.
    pub fn UnLock(&self, lock: Lock<'_>) {
        drop(lock);
    }

    /// Deletes a file or an empty directory (`DeleteFile`).
    pub fn DeleteFile(&self, name: &core::ffi::CStr) -> Result<(), Error> {
        self.process()?;
        // SAFETY: the name is NUL-terminated and the caller is a process.
        if unsafe { DeleteFile(self.as_raw(), name.as_ptr().cast()) } != 0 { Ok(()) } else { Err(self.failure()) }
    }
}

/// The AmigaDOS error for a misuse a reviewed method caught before calling.
fn error(code: u32) -> Error {
    Error { code: code as t::LONG }
}

/// How a date is written, for [`Library::DateToStr`] and
/// [`Library::StrToDate`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum DateFormat {
    /// `FORMAT_DOS`: dd-mmm-yy.
    Dos = t::FORMAT_DOS as u8,
    /// `FORMAT_INT`: yy-mm-dd with Kickstart 2.04, 3.0 and 3.2; the Autodoc
    /// says yy-mmm-dd.
    Int = t::FORMAT_INT as u8,
    /// `FORMAT_USA`: mm-dd-yy.
    Usa = t::FORMAT_USA as u8,
    /// `FORMAT_CDN`: dd-mm-yy.
    Cdn = t::FORMAT_CDN as u8,
    /// `FORMAT_DEF`: the locale's format; `FORMAT_DOS` when `locale.library`
    /// is not active.
    Def = t::FORMAT_DEF as u8,
}

/// What [`Library::AllocDosObject`] allocates. `DOS_CLI` is left to the raw
/// vector: before V39 `FreeDosObject` does not free all of one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum DosObjectType {
    /// `DOS_FILEHANDLE`: a `FileHandle`.
    FileHandle = t::DOS_FILEHANDLE,
    /// `DOS_EXALLCONTROL`: an `ExAllControl`, for `ExAll`.
    ExAllControl = t::DOS_EXALLCONTROL,
    /// `DOS_FIB`: a `FileInfoBlock`.
    Fib = t::DOS_FIB,
    /// `DOS_STDPKT`: a `StandardPacket`; the pointer is to its `sp_Pkt`.
    StdPkt = t::DOS_STDPKT,
    /// `DOS_RDARGS`: an `RDArgs`.
    RdArgs = t::DOS_RDARGS,
}

/// A DOS object from [`Library::AllocDosObject`], freed when dropped. It is
/// reached through its pointer.
pub struct DosObject<'a> {
    dos: &'a Library,
    kind: DosObjectType,
    object: core::ptr::NonNull<core::ffi::c_void>,
}

impl<'a> DosObject<'a> {
    /// Wraps an object obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `object` must have come from `AllocDosObject` with the type `kind`
    /// names, be in use by nothing else, and be freed by nothing else.
    pub unsafe fn from_raw(dos: &'a Library, kind: DosObjectType, object: core::ptr::NonNull<core::ffi::c_void>) -> Self {
        Self { dos, kind, object }
    }

    /// The object, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<core::ffi::c_void> { self.object }

    /// The type it was allocated as.
    pub fn kind(&self) -> DosObjectType { self.kind }

    /// Gives up the object without freeing it.
    pub fn into_raw(self) -> core::ptr::NonNull<core::ffi::c_void> {
        let object = self.object;
        core::mem::forget(self);
        object
    }
}

impl Drop for DosObject<'_> {
    fn drop(&mut self) {
        // SAFETY: AllocDosObject returned this object for this type and nothing else frees it.
        unsafe { FreeDosObject(self.dos.as_raw(), self.kind as t::ULONG, self.object.as_ptr()) };
    }
}

/// What `Examine`, `ExNext` or `ExamineFH` reported about a file or
/// directory: a `FileInfoBlock` allocated by DOS, longword aligned as those
/// vectors need, and freed when dropped. Its fields are read through it;
/// only [`Library::ExNext`] changes them, because the filing system keeps
/// its place in a directory there.
pub struct FileInfo<'a> {
    block: DosObject<'a>,
    /// The directory lock `Examine` filled the block from, while `ExNext`
    /// may continue from it; otherwise zero.
    scan: t::BPTR,
}

impl FileInfo<'_> {
    /// The block, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::FileInfoBlock> { self.block.object.cast() }
}

impl core::ops::Deref for FileInfo<'_> {
    type Target = t::FileInfoBlock;

    fn deref(&self) -> &t::FileInfoBlock {
        // SAFETY: AllocDosObject(DOS_FIB) allocated and initialised a FileInfoBlock
        // that this value owns; it is written only through `&mut self`.
        unsafe { self.block.object.cast().as_ref() }
    }
}

/// A pattern tokenized by [`Library::ParsePattern`], for
/// [`Library::MatchPattern`].
pub struct Pattern<'b>(&'b [u8]);

/// A pattern tokenized by [`Library::ParsePatternNoCase`], for
/// [`Library::MatchPatternNoCase`].
pub struct PatternNoCase<'b>(&'b [u8]);

/// Arguments parsed by [`Library::ReadArgs`]. The strings, numbers and
/// arrays its result array points to are freed when this is dropped.
pub struct Args<'a> {
    dos: &'a Library,
    args: core::ptr::NonNull<t::RDArgs>,
}

impl<'a> Args<'a> {
    /// Wraps the result of a raw `ReadArgs` call, which this value then owns.
    ///
    /// # Safety
    /// `args` must be what `ReadArgs` returned when it allocated the `RDArgs`
    /// itself, and nothing else may pass it to `FreeArgs`.
    pub unsafe fn from_raw(dos: &'a Library, args: core::ptr::NonNull<t::RDArgs>) -> Self { Self { dos, args } }

    /// The `RDArgs`, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::RDArgs> { self.args }

    /// Gives up the arguments without freeing them.
    pub fn into_raw(self) -> core::ptr::NonNull<t::RDArgs> {
        let args = self.args;
        core::mem::forget(self);
        args
    }
}

impl Drop for Args<'_> {
    fn drop(&mut self) {
        // SAFETY: ReadArgs returned and allocated this RDArgs and nothing else frees it.
        unsafe { FreeArgs(self.dos.as_raw(), self.args.as_ptr()) };
    }
}

/// A program loaded by [`Library::LoadSeg`], unloaded when dropped.
pub struct SegList<'a> {
    dos: &'a Library,
    list: t::BPTR,
}

impl<'a> SegList<'a> {
    /// Wraps a segment list obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `list` must be a segment list from `LoadSeg` that nothing else
    /// unloads, and no code in it may run when this value is dropped.
    pub unsafe fn from_raw(dos: &'a Library, list: t::BPTR) -> Self { Self { dos, list } }

    /// The segment list, for raw vector calls. Code in it must not be
    /// running when this value is dropped.
    pub fn as_raw(&self) -> t::BPTR { self.list }

    /// Gives up the segment list without unloading it.
    pub fn into_raw(self) -> t::BPTR {
        let list = self.list;
        core::mem::forget(self);
        list
    }
}

impl Drop for SegList<'_> {
    fn drop(&mut self) {
        // SAFETY: LoadSeg returned this list and nothing else unloads it.
        unsafe { UnLoadSeg(self.dos.as_raw(), self.list) };
    }
}

/// The `GetVar`, `SetVar` and `DeleteVar` flags `dos/var.h` defines.
const VAR_FLAGS: u32 = t::LV_ALIAS | t::LVF_IGNORE | t::GVF_GLOBAL_ONLY | t::GVF_LOCAL_ONLY | t::GVF_BINARY_VAR | t::GVF_DONT_NULL_TERM | t::GVF_SAVE_VAR;

impl Library {
    /// Reports a vector's zero result as the error `IoErr` gives for it.
    fn done(&self, success: bool) -> Result<(), Error> {
        if success { Ok(()) } else { Err(self.failure()) }
    }

    /// Checks for a process and that the file has a handler: a `NIL:` file
    /// has none, and Kickstart 2.04 hangs in `ExamineFH` on one. Used by
    /// every method that sends the file's handler a packet directly.
    fn handled(&self, fh: &File<'_>) -> Result<(), Error> {
        self.process()?;
        // SAFETY: an open file's handle is a FileHandle.
        if unsafe { (*fh.handle.to_ptr::<t::FileHandle>()).fh_Type }.is_null() {
            return Err(error(t::ERROR_ACTION_NOT_KNOWN));
        }
        Ok(())
    }

    /// A lock a vector returned, or the error for a zero one.
    fn locked(&self, lock: t::BPTR) -> Result<Lock<'_>, Error> {
        if lock.is_null() { Err(self.failure()) } else { Ok(Lock { dos: self, lock }) }
    }

    /// The process's output stream, for the vectors that write to it.
    fn output(&self) -> Result<t::BPTR, Error> {
        self.process()?;
        // SAFETY: the caller is a process.
        let output = unsafe { Output(self.as_raw()) };
        if output.is_null() { Err(Error::NO_STREAM) } else { Ok(output) }
    }

    /// Runs a vector that puts a NUL-terminated string into a buffer of a
    /// given length and reports success, and returns the string.
    fn fill<'b>(&self, buffer: &'b mut [u8], call: impl FnOnce(t::STRPTR, t::LONG) -> bool) -> Result<&'b core::ffi::CStr, Error> {
        self.process()?;
        if buffer.is_empty() {
            return Err(error(t::ERROR_LINE_TOO_LONG));
        }
        if !call(buffer.as_mut_ptr(), buffer.len().min(i32::MAX as usize) as t::LONG) {
            return Err(self.failure());
        }
        core::ffi::CStr::from_bytes_until_nul(buffer).map_err(|_| error(t::ERROR_LINE_TOO_LONG))
    }

    /// The flags of a variable call, or the error for bits `dos/var.h` does
    /// not define.
    fn var_flags(&self, flags: t::ULONG) -> Result<t::ULONG, Error> {
        self.process()?;
        if flags & !VAR_FLAGS == 0 { Ok(flags) } else { Err(error(t::ERROR_BAD_NUMBER)) }
    }

    /// Renames or moves a file or directory within one volume (`Rename`).
    /// Fails if `new_name` exists.
    pub fn Rename(&self, old_name: &core::ffi::CStr, new_name: &core::ffi::CStr) -> Result<(), Error> {
        self.process()?;
        // SAFETY: both names are NUL-terminated and the caller is a process.
        self.done(unsafe { Rename(self.as_raw(), old_name.as_ptr().cast(), new_name.as_ptr().cast()) } != 0)
    }

    /// A second lock on what a shared lock is on (`DupLock`). An exclusive
    /// lock cannot be duplicated.
    pub fn DupLock(&self, lock: &Lock<'_>) -> Result<Lock<'_>, Error> {
        self.process()?;
        // SAFETY: the lock is held and the caller is a process.
        self.locked(unsafe { DupLock(self.as_raw(), lock.lock) })
    }

    /// Reports on the file or directory a lock is on (`Examine`). The
    /// result borrows the lock, so that [`Library::ExNext`] can go on to
    /// the entries of a directory.
    ///
    /// ```no_run
    /// use amiga_sys::dos::Access;
    /// let dos = amiga_sys::Dos::open(37)?;
    /// let directory = dos.Lock(c"RAM:", Access::Read)?;
    /// let mut info = dos.Examine(&directory)?;
    /// let mut bytes = 0;
    /// while dos.ExNext(&directory, &mut info)? {
    ///     if info.fib_DirEntryType < 0 {
    ///         bytes += info.fib_Size;
    ///     }
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn Examine<'a>(&'a self, lock: &'a Lock<'_>) -> Result<FileInfo<'a>, Error> {
        self.process()?;
        let block = self.AllocDosObject(DosObjectType::Fib).ok_or(error(t::ERROR_NO_FREE_STORE))?;
        // SAFETY: the lock is held, the block is a longword-aligned FileInfoBlock and the caller is a process.
        if unsafe { Examine(self.as_raw(), lock.lock, block.object.as_ptr().cast()) } == 0 {
            return Err(self.failure());
        }
        // SAFETY: Examine filled the block.
        let directory = unsafe { block.object.cast::<t::FileInfoBlock>().as_ref() }.fib_DirEntryType > 0;
        Ok(FileInfo { block, scan: if directory { lock.lock } else { t::BPTR::NULL } })
    }

    /// Reports on the next entry of a directory (`ExNext`), replacing what
    /// `info` held. `Ok(false)` after the last entry. `info` must be what
    /// [`Library::Examine`] returned for this lock on a directory, and not
    /// yet have reached the end; otherwise the call is not made and the
    /// error is `ERROR_OBJECT_WRONG_TYPE`.
    pub fn ExNext(&self, lock: &Lock<'_>, info: &mut FileInfo<'_>) -> Result<bool, Error> {
        self.process()?;
        if info.scan.is_null() || info.scan != lock.lock {
            return Err(error(t::ERROR_OBJECT_WRONG_TYPE));
        }
        // SAFETY: Examine filled the block from this directory lock, which is still held, and only ExNext changed it since.
        if unsafe { ExNext(self.as_raw(), lock.lock, info.block.object.as_ptr().cast()) } != 0 {
            return Ok(true);
        }
        info.scan = t::BPTR::NULL;
        let failure = self.failure();
        if failure == error(t::ERROR_NO_MORE_ENTRIES) { Ok(false) } else { Err(failure) }
    }

    /// Reports on the volume a lock is on (`Info`): its size, how much is
    /// used, and its state.
    pub fn Info(&self, lock: &Lock<'_>) -> Result<t::InfoData, Error> {
        self.process()?;
        // Room to place an InfoData on a longword boundary, as Info needs.
        let mut room = [0u16; (size_of::<t::InfoData>() + 2) / 2];
        let start = room.as_mut_ptr().cast::<u8>();
        // SAFETY: skipping 0 or 2 bytes stays inside `room` and leaves room for an InfoData.
        let data = unsafe { start.add(start as usize & 2) }.cast::<t::InfoData>();
        // SAFETY: the lock is held, `data` is longword aligned and writable, and the caller is a process.
        self.done(unsafe { Info(self.as_raw(), lock.lock, data) } != 0)?;
        // SAFETY: `data` is aligned and holds zeroes or what Info wrote; every bit pattern is an InfoData.
        Ok(unsafe { data.read() })
    }

    /// Creates a directory (`CreateDir`) and returns an exclusive lock on it.
    pub fn CreateDir(&self, name: &core::ffi::CStr) -> Result<Lock<'_>, Error> {
        self.process()?;
        // SAFETY: the name is NUL-terminated and the caller is a process.
        self.locked(unsafe { CreateDir(self.as_raw(), name.as_ptr().cast()) })
    }

    /// Runs `scope` with the directory of `lock` as the process's current
    /// directory (`CurrentDir`), and puts the previous one back afterwards.
    /// The NDK vector exchanges two locks and leaves the caller to keep
    /// both alive and restore the first; this method does that.
    pub fn CurrentDir<R>(&self, lock: &Lock<'_>, scope: impl FnOnce() -> R) -> Result<R, Error> {
        /// Makes a lock the current directory again when dropped.
        struct Restore<'a>(&'a Library, t::BPTR);
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                // SAFETY: this is the lock CurrentDir returned, which its owner still holds.
                unsafe { CurrentDir(self.0.as_raw(), self.1) };
            }
        }
        self.process()?;
        // SAFETY: the lock is held for the whole call and the caller is a process.
        let _restore = Restore(self, unsafe { CurrentDir(self.as_raw(), lock.lock) });
        Ok(scope())
    }

    /// Loads a program file (`LoadSeg`). It is unloaded when the result is
    /// dropped.
    ///
    /// # Safety
    /// If the file is a load module it must be a well-formed one, as a
    /// linker writes it: the loader writes to the offsets its relocation
    /// tables give, and the NDK does not say that it checks them.
    pub unsafe fn LoadSeg(&self, name: &core::ffi::CStr) -> Result<SegList<'_>, Error> {
        self.process()?;
        // SAFETY: the name is NUL-terminated, so the overlay arguments are not read; the caller is a process and vouches for the file.
        let list = unsafe { LoadSeg(self.as_raw(), name.as_ptr().cast()) };
        if list.is_null() { Err(self.failure()) } else { Ok(SegList { dos: self, list }) }
    }

    /// Unloads a program (`UnLoadSeg`), as dropping it does.
    pub fn UnLoadSeg(&self, seglist: SegList<'_>) {
        drop(seglist);
    }

    /// Sets the comment of a file or directory (`SetComment`). The ROM
    /// filing system and `RAM:` take up to 80 characters.
    pub fn SetComment(&self, name: &core::ffi::CStr, comment: &core::ffi::CStr) -> Result<(), Error> {
        self.process()?;
        // SAFETY: both strings are NUL-terminated and the caller is a process.
        self.done(unsafe { SetComment(self.as_raw(), name.as_ptr().cast(), comment.as_ptr().cast()) } != 0)
    }

    /// Sets the protection bits of a file or directory (`SetProtection`):
    /// the `FIBF_` bits, of which read, write, execute and delete are
    /// allowed when clear.
    pub fn SetProtection(&self, name: &core::ffi::CStr, protect: t::LONG) -> Result<(), Error> {
        self.process()?;
        // SAFETY: the name is NUL-terminated and the caller is a process.
        self.done(unsafe { SetProtection(self.as_raw(), name.as_ptr().cast(), protect) } != 0)
    }

    /// The date and time now (`DateStamp`): all zero if the clock is unset.
    pub fn DateStamp(&self) -> t::DateStamp {
        let mut date = t::DateStamp { ds_Days: 0, ds_Minute: 0, ds_Tick: 0 };
        // SAFETY: `date` is a writable DateStamp.
        unsafe { DateStamp(self.as_raw(), &mut date) };
        date
    }

    /// A lock on the directory that holds what `lock` is on (`ParentDir`).
    /// `None` for the root of a filing system, and when the caller is not a
    /// process; the Autodoc names no other failure.
    pub fn ParentDir(&self, lock: &Lock<'_>) -> Option<Lock<'_>> {
        self.process().ok()?;
        // SAFETY: the lock is held and the caller is a process.
        let parent = unsafe { ParentDir(self.as_raw(), lock.lock) };
        (!parent.is_null()).then_some(Lock { dos: self, lock: parent })
    }

    /// Allocates a DOS object with no tags (`AllocDosObject`). It is freed
    /// when the result is dropped.
    pub fn AllocDosObject(&self, type_: DosObjectType) -> Option<DosObject<'_>> {
        let tags = t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 };
        // SAFETY: the type is one dos/dos.h defines and the tag list is empty and terminated.
        let object = core::ptr::NonNull::new(unsafe { AllocDosObject(self.as_raw(), type_ as t::ULONG, &tags) })?;
        Some(DosObject { dos: self, kind: type_, object })
    }

    /// Frees a DOS object (`FreeDosObject`), as dropping it does.
    pub fn FreeDosObject(&self, object: DosObject<'_>) {
        drop(object);
    }

    /// Reads the next byte of a file through its buffer (`FGetC`). `None`
    /// at the end of the file or on an error. Use [`Library::Flush`]
    /// between buffered and unbuffered calls on one file.
    pub fn FGetC(&self, fh: &File<'_>) -> Option<u8> {
        self.process().ok()?;
        // SAFETY: the file is open and the caller is a process.
        u8::try_from(unsafe { FGetC(self.as_raw(), fh.handle) }).ok()
    }

    /// Writes a byte to a file through its buffer (`FPutC`).
    pub fn FPutC(&self, fh: &File<'_>, ch: u8) -> Result<(), Error> {
        self.process()?;
        // SAFETY: the file is open and the caller is a process.
        self.done(unsafe { FPutC(self.as_raw(), fh.handle, t::LONG::from(ch)) } != t::ENDSTREAMCH)
    }

    /// Pushes a byte back to be read again (`UnGetC`), or for `None` the
    /// byte last read. One byte can always be pushed back after a buffered
    /// read. False if it could not be; also the vector's result for a
    /// pushed-back zero byte.
    pub fn UnGetC(&self, fh: &File<'_>, character: Option<u8>) -> bool {
        // SAFETY: the file is open and the caller is a process.
        crate::in_process() && unsafe { UnGetC(self.as_raw(), fh.handle, character.map_or(-1, t::LONG::from)) } != 0
    }

    /// Reads whole blocks of `blocklen` bytes through the file's buffer
    /// (`FRead`), as many as fit in `block`. Returns how many blocks were
    /// read: fewer than fit at the end of the file or on an error.
    pub fn FRead(&self, fh: &File<'_>, block: &mut [u8], blocklen: usize) -> usize {
        let number = block.len().checked_div(blocklen).unwrap_or(0);
        if number == 0 || !crate::in_process() {
            return 0;
        }
        // SAFETY: `block` is writable for `number` blocks, neither count is zero, the file is open and the caller is a process.
        unsafe { FRead(self.as_raw(), fh.handle, block.as_mut_ptr().cast(), blocklen as t::ULONG, number as t::ULONG) }.max(0) as usize
    }

    /// Writes whole blocks of `blocklen` bytes through the file's buffer
    /// (`FWrite`), as many as `block` holds. Returns how many blocks were
    /// written.
    pub fn FWrite(&self, fh: &File<'_>, block: &[u8], blocklen: usize) -> usize {
        let number = block.len().checked_div(blocklen).unwrap_or(0);
        if number == 0 || !crate::in_process() {
            return 0;
        }
        // SAFETY: `block` is readable for `number` blocks, neither count is zero, the file is open and the caller is a process.
        unsafe { FWrite(self.as_raw(), fh.handle, block.as_ptr().cast(), blocklen as t::ULONG, number as t::ULONG) }.max(0) as usize
    }

    /// Reads a line through the file's buffer (`FGets`): up to and
    /// including its newline, or as much as fits with a NUL. `Ok(None)` at
    /// the end of the file. A buffer of less than two bytes is
    /// `ERROR_LINE_TOO_LONG`. Before V39 the vector writes one byte more
    /// than it is told, so it is told one less.
    ///
    /// ```no_run
    /// let dos = amiga_sys::Dos::open(37)?;
    /// if let Some(input) = dos.Input() {
    ///     let mut buffer = [0u8; 256];
    ///     while let Some(line) = dos.FGets(&input, &mut buffer)? {
    ///         dos.PutStr(line)?;
    ///     }
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn FGets<'b>(&self, fh: &File<'_>, buf: &'b mut [u8]) -> Result<Option<&'b core::ffi::CStr>, Error> {
        self.process()?;
        if buf.len() < 2 {
            return Err(error(t::ERROR_LINE_TOO_LONG));
        }
        let buflen = (buf.len() - usize::from(self.version() < 39)).min(u32::MAX as usize);
        // SAFETY: the vector writes at most `buflen` bytes, or one more before V39, all inside `buf`; the file is open and the caller is a process.
        if unsafe { FGets(self.as_raw(), fh.handle, buf.as_mut_ptr(), buflen as t::ULONG) }.is_null() {
            let failure = self.failure();
            return if failure.code == 0 { Ok(None) } else { Err(failure) };
        }
        core::ffi::CStr::from_bytes_until_nul(buf).map(Some).map_err(|_| error(t::ERROR_LINE_TOO_LONG))
    }

    /// Writes a string to a file through its buffer (`FPuts`). No newline
    /// is added.
    pub fn FPuts(&self, fh: &File<'_>, str: &core::ffi::CStr) -> Result<(), Error> {
        self.process()?;
        // SAFETY: the string is NUL-terminated, the file is open and the caller is a process.
        self.done(unsafe { FPuts(self.as_raw(), fh.handle, str.as_ptr().cast()) } == 0)
    }

    /// Writes out what is buffered for a file, or drops what was read ahead
    /// and seeks back to where reading stopped (`Flush`). V37 reports
    /// success whatever happened, and does nothing for a file that never
    /// had a buffered call.
    pub fn Flush(&self, fh: &File<'_>) -> Result<(), Error> {
        self.process()?;
        // SAFETY: the file is open and the caller is a process.
        self.done(unsafe { Flush(self.as_raw(), fh.handle) } != 0)
    }

    /// A lock on the file an open file handle is on (`DupLockFromFH`).
    /// Fails for a file opened in an exclusive mode.
    pub fn DupLockFromFH(&self, fh: &File<'_>) -> Result<Lock<'_>, Error> {
        self.handled(fh)?;
        // SAFETY: the file is open with a handler and the caller is a process.
        self.locked(unsafe { DupLockFromFH(self.as_raw(), fh.handle) })
    }

    /// Opens the file a lock is on (`OpenFromLock`). The lock becomes part
    /// of the file; if opening fails it is handed back with the error.
    pub fn OpenFromLock<'a>(&'a self, lock: Lock<'a>) -> Result<File<'a>, (Error, Lock<'a>)> {
        if let Err(failure) = self.process() {
            return Err((failure, lock));
        }
        // SAFETY: the lock is held and the caller is a process.
        let handle = unsafe { OpenFromLock(self.as_raw(), lock.lock) };
        if handle.is_null() {
            return Err((self.failure(), lock));
        }
        // The file owns the lock now.
        lock.into_raw();
        Ok(File { dos: self, handle, owned: true })
    }

    /// A shared lock on the directory an open file is in (`ParentOfFH`).
    pub fn ParentOfFH(&self, fh: &File<'_>) -> Result<Lock<'_>, Error> {
        self.handled(fh)?;
        // SAFETY: the file is open with a handler and the caller is a process.
        self.locked(unsafe { ParentOfFH(self.as_raw(), fh.handle) })
    }

    /// Reports on an open file (`ExamineFH`). Its size may not include
    /// what was written since it was opened.
    pub fn ExamineFH<'a>(&'a self, fh: &File<'_>) -> Result<FileInfo<'a>, Error> {
        self.handled(fh)?;
        let block = self.AllocDosObject(DosObjectType::Fib).ok_or(error(t::ERROR_NO_FREE_STORE))?;
        // SAFETY: the file is open with a handler, the block is a longword-aligned FileInfoBlock and the caller is a process.
        self.done(unsafe { ExamineFH(self.as_raw(), fh.handle, block.object.as_ptr().cast()) } != 0)?;
        Ok(FileInfo { block, scan: t::BPTR::NULL })
    }

    /// Sets the date a file or directory was last changed (`SetFileDate`).
    pub fn SetFileDate(&self, name: &core::ffi::CStr, date: &t::DateStamp) -> Result<(), Error> {
        self.process()?;
        // SAFETY: the name is NUL-terminated, the date is readable and the caller is a process.
        self.done(unsafe { SetFileDate(self.as_raw(), name.as_ptr().cast(), date) } != 0)
    }

    /// The full path of what a shared lock is on (`NameFromLock`), put
    /// into `buffer`. `ERROR_LINE_TOO_LONG` if it does not fit. If the
    /// volume is not mounted the system asks the user for it.
    pub fn NameFromLock<'b>(&self, lock: &Lock<'_>, buffer: &'b mut [u8]) -> Result<&'b core::ffi::CStr, Error> {
        // SAFETY: `fill` gives a writable buffer and its length and checks for a process; the lock is held.
        self.fill(buffer, |buffer, len| unsafe { NameFromLock(self.as_raw(), lock.lock, buffer, len) } != 0)
    }

    /// The full path of an open file (`NameFromFH`), put into `buffer`.
    pub fn NameFromFH<'b>(&self, fh: &File<'_>, buffer: &'b mut [u8]) -> Result<&'b core::ffi::CStr, Error> {
        self.handled(fh)?;
        // SAFETY: `fill` gives a writable buffer and its length; the file is open with a handler and the caller is a process.
        self.fill(buffer, |buffer, len| unsafe { NameFromFH(self.as_raw(), fh.handle, buffer, len) } != 0)
    }

    /// Whether two locks are on the same object (`SameLock`): `LOCK_SAME`,
    /// `LOCK_SAME_VOLUME` or `LOCK_DIFFERENT`. Compare the result for
    /// equality with those; more may be added.
    pub fn SameLock(&self, lock1: &Lock<'_>, lock2: &Lock<'_>) -> Result<t::LONG, Error> {
        self.process()?;
        // SAFETY: both locks are held and the caller is a process.
        Ok(unsafe { SameLock(self.as_raw(), lock1.lock, lock2.lock) })
    }

    /// Truncates or extends a file to a position (`SetFileSize`) and
    /// returns its new size. The bytes of an extension hold anything, and
    /// where the file position is left differs between filing systems.
    pub fn SetFileSize(&self, fh: &File<'_>, pos: t::LONG, mode: SeekFrom) -> Result<t::LONG, Error> {
        self.handled(fh)?;
        // SAFETY: the file is open with a handler and the caller is a process.
        let size = unsafe { SetFileSize(self.as_raw(), fh.handle, pos, mode as t::LONG) };
        if size == -1 { Err(self.failure()) } else { Ok(size) }
    }

    /// Sets what [`Library::IoErr`] returns (`SetIoErr`) and returns what it
    /// was. Does nothing and returns zero when the caller is not a process.
    pub fn SetIoErr(&self, result: t::LONG) -> t::LONG {
        // SAFETY: the caller is a process.
        if crate::in_process() { unsafe { SetIoErr(self.as_raw(), result) } } else { 0 }
    }

    /// Puts the message for an error code into `buffer`, after `header` and
    /// a colon (`Fault`), and returns its length. Zero for code zero. The
    /// Autodoc says [`Library::IoErr`] then returns `code`; with Kickstart
    /// 2.04, 3.0 and 3.2 it does not.
    pub fn Fault(&self, code: t::LONG, header: &core::ffi::CStr, buffer: &mut [u8]) -> usize {
        if buffer.is_empty() || !crate::in_process() {
            return 0;
        }
        let len = buffer.len().min(i16::MAX as usize);
        // SAFETY: the header is NUL-terminated, `buffer` is writable for `len` bytes and the caller is a process.
        (unsafe { Fault(self.as_raw(), code, header.as_ptr().cast(), buffer.as_mut_ptr(), len as t::LONG) }.max(0) as usize).min(len)
    }

    /// Writes the message for an error code, after `header` and a colon,
    /// to the process's error or output stream (`PrintFault`). False if it
    /// could not, or if the process has no output stream.
    pub fn PrintFault(&self, code: t::LONG, header: &core::ffi::CStr) -> bool {
        // SAFETY: the header is NUL-terminated and the caller is a process with an output stream.
        self.output().is_ok() && unsafe { PrintFault(self.as_raw(), code, header.as_ptr().cast()) } != 0
    }

    /// The name of the directory the shell shows as current
    /// (`GetCurrentDirName`), put into `buf`. Fails with
    /// `ERROR_OBJECT_WRONG_TYPE` when the process has no CLI.
    pub fn GetCurrentDirName<'b>(&self, buf: &'b mut [u8]) -> Result<&'b core::ffi::CStr, Error> {
        // SAFETY: `fill` gives a writable buffer and its length and checks for a process.
        self.fill(buf, |buf, len| unsafe { GetCurrentDirName(self.as_raw(), buf, len) } != 0)
    }

    /// Sets the name the shell shows for the current directory
    /// (`SetCurrentDirName`); the directory itself is not changed. False if
    /// the name is too long, or the caller is not a process.
    pub fn SetCurrentDirName(&self, name: &core::ffi::CStr) -> bool {
        // SAFETY: the name is NUL-terminated and the caller is a process.
        crate::in_process() && unsafe { SetCurrentDirName(self.as_raw(), name.as_ptr().cast()) } != 0
    }

    /// The name of the program the shell is running (`GetProgramName`),
    /// put into `buf` and cut short if it does not fit.
    pub fn GetProgramName<'b>(&self, buf: &'b mut [u8]) -> Result<&'b core::ffi::CStr, Error> {
        // SAFETY: `fill` gives a writable buffer and its length and checks for a process.
        self.fill(buf, |buf, len| unsafe { GetProgramName(self.as_raw(), buf, len) } != 0)
    }

    /// Sets the name of the program the shell is running
    /// (`SetProgramName`). False if it is too long, or the caller is not a
    /// process.
    pub fn SetProgramName(&self, name: &core::ffi::CStr) -> bool {
        // SAFETY: the name is NUL-terminated and the caller is a process.
        crate::in_process() && unsafe { SetProgramName(self.as_raw(), name.as_ptr().cast()) } != 0
    }

    /// The shell's prompt (`GetPrompt`), put into `buf`.
    pub fn GetPrompt<'b>(&self, buf: &'b mut [u8]) -> Result<&'b core::ffi::CStr, Error> {
        // SAFETY: `fill` gives a writable buffer and its length and checks for a process.
        self.fill(buf, |buf, len| unsafe { GetPrompt(self.as_raw(), buf, len) } != 0)
    }

    /// Sets the shell's prompt (`SetPrompt`), which stays set after the
    /// program ends. False if it is too long, or the caller is not a
    /// process.
    pub fn SetPrompt(&self, name: &core::ffi::CStr) -> bool {
        // SAFETY: the name is NUL-terminated and the caller is a process.
        crate::in_process() && unsafe { SetPrompt(self.as_raw(), name.as_ptr().cast()) } != 0
    }

    /// True when a device, named with its colon, is a filing system
    /// (`IsFileSystem`).
    pub fn IsFileSystem(&self, name: &core::ffi::CStr) -> bool {
        // SAFETY: the name is NUL-terminated and the caller is a process.
        crate::in_process() && unsafe { IsFileSystem(self.as_raw(), name.as_ptr().cast()) } != 0
    }

    /// Writes a date as text (`DateToStr`): the day of the week into
    /// `day`, the date into `date` and the time into `time`, each a
    /// NUL-terminated string in a buffer of `LEN_DATSTRING` bytes, for
    /// those given. With `substitute` (`DTF_SUBST`) the date may read
    /// "Today" or a day's name. False if `stamp` is not a valid date: one
    /// with days below zero, minutes outside 0 to 1439 or ticks outside 0
    /// to 2999 is refused without calling.
    pub fn DateToStr(&self, stamp: &t::DateStamp, format: DateFormat, substitute: bool, day: Option<&mut [u8; t::LEN_DATSTRING as usize]>, date: Option<&mut [u8; t::LEN_DATSTRING as usize]>, time: Option<&mut [u8; t::LEN_DATSTRING as usize]>) -> bool {
        let buffer = |buffer: Option<&mut [u8; t::LEN_DATSTRING as usize]>| buffer.map_or(core::ptr::null_mut(), |buffer| buffer.as_mut_ptr());
        let mut datetime = t::DateTime {
            dat_Stamp: *stamp,
            dat_Format: format as u8,
            dat_Flags: if substitute { t::DTF_SUBST as u8 } else { 0 },
            dat_StrDay: buffer(day),
            dat_StrDate: buffer(date),
            dat_StrTime: buffer(time),
        };
        let valid = stamp.ds_Days >= 0 && (0..1440).contains(&stamp.ds_Minute) && (0..3000).contains(&stamp.ds_Tick);
        // SAFETY: the stamp is in range, each buffer is NULL or writable for LEN_DATSTRING bytes, and the caller is a process.
        valid && crate::in_process() && unsafe { DateToStr(self.as_raw(), &mut datetime) } != 0
    }

    /// Reads a date, a time or both from text (`StrToDate`) into `stamp`,
    /// leaving the days or the time of day as they were for a string not
    /// given. `date` is in `format`, or a word such as "Today", "Tomorrow"
    /// or a day's name, which with `future` (`DTF_FUTURE`) means the coming
    /// one and not the last; `time` is hh:mm:ss. False if a string cannot
    /// be read as that, or is `LEN_DATSTRING` bytes or longer.
    pub fn StrToDate(&self, stamp: &mut t::DateStamp, format: DateFormat, future: bool, date: Option<&core::ffi::CStr>, time: Option<&core::ffi::CStr>) -> bool {
        // The DateTime fields are not const: give the vector copies it may write to.
        let mut copies = [[0u8; t::LEN_DATSTRING as usize]; 2];
        let mut pointers = [core::ptr::null_mut(); 2];
        for (index, text) in [date, time].into_iter().enumerate() {
            let Some(text) = text else { continue };
            let Some(copy) = copies[index].get_mut(..text.to_bytes().len()).filter(|copy| copy.len() < t::LEN_DATSTRING as usize) else {
                return false;
            };
            copy.copy_from_slice(text.to_bytes());
            pointers[index] = copies[index].as_mut_ptr();
        }
        let mut datetime = t::DateTime {
            dat_Stamp: *stamp,
            dat_Format: format as u8,
            dat_Flags: if future { t::DTF_FUTURE as u8 } else { 0 },
            dat_StrDay: core::ptr::null_mut(),
            dat_StrDate: pointers[0],
            dat_StrTime: pointers[1],
        };
        // SAFETY: each string is NULL or NUL-terminated in a writable buffer, and the caller is a process.
        if !crate::in_process() || unsafe { StrToDate(self.as_raw(), &mut datetime) } == 0 {
            return false;
        }
        *stamp = datetime.dat_Stamp;
        true
    }

    /// Parses the process's command line, or what remains to be read of
    /// its input stream up to a newline, by a template (`ReadArgs`).
    /// `array` takes one result per template option, in order: for a
    /// string a pointer to it, for `/N` a pointer to the number, for `/S`
    /// and `/T` zero or not, for `/M` a pointer to a NULL-terminated array
    /// of string pointers; an option not given leaves its entry as it was.
    /// What the pointers lead to is freed when the result is dropped.
    /// A template of more options than `array` holds, or more than
    /// `MAX_TEMPLATE_ITEMS`, or with a modifier other than `/S`, `/K`,
    /// `/N`, `/T`, `/A`, `/F` and `/M`, or with more than one `/M`, is
    /// `ERROR_BAD_TEMPLATE`. The
    /// process needs both an input and an output stream: for an argument
    /// of `?` the template is written out and a line read.
    ///
    /// ```no_run
    /// let dos = amiga_sys::Dos::open(37)?;
    /// let mut array = [0i32; 2];
    /// let args = dos.ReadArgs(c"FROM/A,ALL/S", &mut array)?;
    /// // SAFETY: FROM is required, so ReadArgs stored a string that lives as long as `args`.
    /// let from = unsafe { core::ffi::CStr::from_ptr(array[0] as *const _) };
    /// let all = array[1] != 0;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn ReadArgs(&self, arg_template: &core::ffi::CStr, array: &mut [t::LONG]) -> Result<Args<'_>, Error> {
        self.output()?;
        // SAFETY: the caller is a process.
        if unsafe { Input(self.as_raw()) }.is_null() {
            return Err(Error::NO_STREAM);
        }
        let template = arg_template.to_bytes();
        let options = template.iter().filter(|&&byte| byte == b',').count() + 1;
        let modifiers = template.windows(2).filter(|pair| pair[0] == b'/').all(|pair| b"SKNTAFM".contains(&pair[1].to_ascii_uppercase()));
        let multiples = template.windows(2).filter(|pair| pair[0] == b'/' && pair[1].eq_ignore_ascii_case(&b'M')).count();
        if options > array.len() || options > t::MAX_TEMPLATE_ITEMS as usize || !modifiers || multiples > 1 || template.ends_with(b"/") {
            return Err(error(t::ERROR_BAD_TEMPLATE));
        }
        // SAFETY: the template is NUL-terminated with the modifiers the Autodoc defines and at most one `/M`, `array` has an entry for each of its options, DOS allocates the RDArgs, and the caller is a process with input and output streams.
        let args = unsafe { ReadArgs(self.as_raw(), arg_template.as_ptr().cast(), array.as_mut_ptr(), core::ptr::null_mut()) };
        core::ptr::NonNull::new(args).map(|args| Args { dos: self, args }).ok_or_else(|| self.failure())
    }

    /// Frees parsed arguments (`FreeArgs`), as dropping them does.
    pub fn FreeArgs(&self, args: Args<'_>) {
        drop(args);
    }

    /// The position of a keyword among a template's options (`FindArg`),
    /// abbreviations included. The template comes first, as the vector
    /// takes it and the Autodoc's synopsis shows it; the NDK prototype
    /// names the two arguments the other way round.
    pub fn FindArg(&self, arg_template: &core::ffi::CStr, keyword: &core::ffi::CStr) -> Option<usize> {
        // SAFETY: both strings are NUL-terminated.
        usize::try_from(unsafe { FindArg(self.as_raw(), arg_template.as_ptr().cast(), keyword.as_ptr().cast()) }).ok()
    }

    /// Reads a decimal number from the start of a string, after any spaces
    /// and tabs (`StrToLong`). Returns how many characters were used, the
    /// spaces and tabs included, and the number; `None` if there are no
    /// digits.
    pub fn StrToLong(&self, string: &core::ffi::CStr) -> Option<(usize, t::LONG)> {
        let mut value = 0;
        // SAFETY: the string is NUL-terminated and `value` is writable.
        let used = unsafe { StrToLong(self.as_raw(), string.as_ptr().cast(), &mut value) };
        // Before V39 the result for no digits is the count of spaces and tabs, not -1.
        let blank = string.to_bytes().iter().take_while(|&&byte| byte == b' ' || byte == b'\t').count();
        usize::try_from(used).ok().filter(|&used| used > blank).map(|used| (used, value))
    }

    /// Tokenizes a pattern for [`Library::MatchPattern`] into `patbuf`
    /// (`ParsePattern`), and tells whether it has wildcards. `None` if
    /// `patbuf` is too small, twice the pattern's length and two bytes
    /// being enough, or on another error.
    pub fn ParsePattern<'b>(&self, pat: &core::ffi::CStr, patbuf: &'b mut [u8]) -> Option<(Pattern<'b>, bool)> {
        let len = self.pattern_room(patbuf)?;
        // SAFETY: the pattern is NUL-terminated, `patbuf` is writable for `len` bytes and the caller is a process.
        let wild = unsafe { ParsePattern(self.as_raw(), pat.as_ptr().cast(), patbuf.as_mut_ptr(), len) };
        (wild >= 0).then_some((Pattern(patbuf), wild != 0))
    }

    /// True when a string matches a pattern, upper and lower case being
    /// different (`MatchPattern`). False also when the pattern nests
    /// deeper than the stack allows.
    pub fn MatchPattern(&self, patbuf: &Pattern<'_>, str: &core::ffi::CStr) -> bool {
        // SAFETY: ParsePattern wrote the tokens, the string is NUL-terminated and the caller is a process.
        crate::in_process() && unsafe { MatchPattern(self.as_raw(), patbuf.0.as_ptr(), str.as_ptr().cast()) } != 0
    }

    /// The last component of a path (`FilePart`): for `xxx:yyy/zzz/qqq`,
    /// `qqq`.
    pub fn FilePart<'p>(&self, path: &'p core::ffi::CStr) -> &'p core::ffi::CStr {
        // SAFETY: the path is NUL-terminated.
        let part = unsafe { FilePart(self.as_raw(), path.as_ptr().cast()) };
        let offset = (part as usize).wrapping_sub(path.as_ptr() as usize);
        path.to_bytes_with_nul().get(offset..).and_then(|part| core::ffi::CStr::from_bytes_with_nul(part).ok()).unwrap_or(path)
    }

    /// A path without its last component (`PathPart`): for
    /// `xxx:yyy/zzz/qqq`, `xxx:yyy/zzz`.
    pub fn PathPart<'p>(&self, path: &'p core::ffi::CStr) -> &'p [u8] {
        // SAFETY: the path is NUL-terminated.
        let end = unsafe { PathPart(self.as_raw(), path.as_ptr().cast()) };
        path.to_bytes().get(..(end as usize).wrapping_sub(path.as_ptr() as usize)).unwrap_or_default()
    }

    /// Appends a file, directory or path to the path in `dirname`, with a
    /// separator if one is needed (`AddPart`); an absolute `filename`
    /// replaces it. `dirname` holds a NUL-terminated string and the room
    /// for the result. False, and `dirname` unchanged, if there is no NUL
    /// in it or the result does not fit.
    pub fn AddPart(&self, dirname: &mut [u8], filename: &core::ffi::CStr) -> bool {
        // SAFETY: `dirname` holds a NUL-terminated string in a writable buffer of the length given, not zero, and the file name is NUL-terminated.
        dirname.contains(&0) && unsafe { AddPart(self.as_raw(), dirname.as_mut_ptr(), filename.as_ptr().cast(), dirname.len().min(i32::MAX as usize) as t::ULONG) } != 0
    }

    /// Sets a local or environment variable to the bytes of `buffer`
    /// (`SetVar`). `flags` are `LV_VAR` or `LV_ALIAS` and the `GVF_` flags
    /// of `dos/var.h`; a local variable is set unless `GVF_GLOBAL_ONLY` is
    /// given. Other flags are `ERROR_BAD_NUMBER`, and a name with two
    /// slashes together, which crashes before V47, is
    /// `ERROR_INVALID_COMPONENT_NAME`.
    ///
    /// ```no_run
    /// use amiga_sys::types::GVF_LOCAL_ONLY;
    /// let dos = amiga_sys::Dos::open(37)?;
    /// dos.SetVar(c"Depth", b"8", GVF_LOCAL_ONLY)?;
    /// let mut value = [0u8; 16];
    /// let length = dos.GetVar(c"Depth", &mut value, GVF_LOCAL_ONLY)?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn SetVar(&self, name: &core::ffi::CStr, buffer: &[u8], flags: t::ULONG) -> Result<(), Error> {
        let flags = self.var_flags(flags)?;
        if name.to_bytes().windows(2).any(|pair| pair == b"//") {
            return Err(error(t::ERROR_INVALID_COMPONENT_NAME));
        }
        let size = buffer.len().min(i32::MAX as usize) as t::LONG;
        // SAFETY: the name is NUL-terminated and has no "//", `buffer` is readable for `size` bytes and the caller is a process.
        self.done(unsafe { SetVar(self.as_raw(), name.as_ptr().cast(), buffer.as_ptr(), size, flags as t::LONG) } != 0)
    }

    /// Reads a local or environment variable into `buffer` (`GetVar`), up
    /// to its first newline unless `GVF_BINARY_VAR` is given, and returns
    /// how many bytes were put there, the NUL after them not counted. What
    /// does not fit is cut off; [`Library::IoErr`] then gives the full
    /// size. A local variable is looked for first, then a global one.
    /// `flags` are as for [`Library::SetVar`].
    pub fn GetVar(&self, name: &core::ffi::CStr, buffer: &mut [u8], flags: t::ULONG) -> Result<usize, Error> {
        let flags = self.var_flags(flags)?;
        let size = buffer.len().min(i32::MAX as usize);
        // SAFETY: the name is NUL-terminated, `buffer` is writable for `size` bytes and the caller is a process.
        let length = unsafe { GetVar(self.as_raw(), name.as_ptr().cast(), buffer.as_mut_ptr(), size as t::LONG, flags as t::LONG) };
        usize::try_from(length).map(|length| length.min(size)).map_err(|_| self.failure())
    }

    /// Deletes a local variable, or failing that a global one
    /// (`DeleteVar`). `flags` are as for [`Library::SetVar`].
    pub fn DeleteVar(&self, name: &core::ffi::CStr, flags: t::ULONG) -> Result<(), Error> {
        let flags = self.var_flags(flags)?;
        // SAFETY: the name is NUL-terminated and the caller is a process.
        self.done(unsafe { DeleteVar(self.as_raw(), name.as_ptr().cast(), flags) } != 0)
    }

    /// Writes bytes to the process's output stream through its buffer
    /// (`WriteChars`). Returns how many were written.
    pub fn WriteChars(&self, buf: &[u8]) -> Result<usize, Error> {
        self.output()?;
        if buf.is_empty() {
            return Ok(0);
        }
        let buflen = buf.len().min(i32::MAX as usize) as t::ULONG;
        // SAFETY: `buf` is readable for `buflen` bytes and the caller is a process with an output stream.
        usize::try_from(unsafe { WriteChars(self.as_raw(), buf.as_ptr(), buflen) }).map_err(|_| self.failure())
    }

    /// Writes a string to the process's output stream through its buffer
    /// (`PutStr`). No newline is added.
    pub fn PutStr(&self, str: &core::ffi::CStr) -> Result<(), Error> {
        self.output()?;
        // SAFETY: the string is NUL-terminated and the caller is a process with an output stream.
        self.done(unsafe { PutStr(self.as_raw(), str.as_ptr().cast()) } == 0)
    }

    /// The length to tell a pattern parser for a buffer, when the caller is
    /// a process and there is a buffer.
    fn pattern_room(&self, patbuf: &[u8]) -> Option<t::LONG> {
        (!patbuf.is_empty() && crate::in_process()).then_some(patbuf.len().min(i32::MAX as usize) as t::LONG)
    }

    /// Tokenizes a pattern for [`Library::MatchPatternNoCase`] into
    /// `patbuf` (`ParsePatternNoCase`), and tells whether it has wildcards.
    /// `None` as for [`Library::ParsePattern`]. V37 leaves the letters of a
    /// character class such as `[a-z]` in the case they were written in,
    /// so that they match only upper case text unless written in upper
    /// case.
    pub fn ParsePatternNoCase<'b>(&self, pat: &core::ffi::CStr, patbuf: &'b mut [u8]) -> Option<(PatternNoCase<'b>, bool)> {
        let len = self.pattern_room(patbuf)?;
        // SAFETY: the pattern is NUL-terminated, `patbuf` is writable for `len` bytes and the caller is a process.
        let wild = unsafe { ParsePatternNoCase(self.as_raw(), pat.as_ptr().cast(), patbuf.as_mut_ptr(), len) };
        (wild >= 0).then_some((PatternNoCase(patbuf), wild != 0))
    }

    /// True when a string matches a pattern, upper and lower case being
    /// the same (`MatchPatternNoCase`). False also when the pattern nests
    /// deeper than the stack allows.
    pub fn MatchPatternNoCase(&self, patbuf: &PatternNoCase<'_>, str: &core::ffi::CStr) -> bool {
        // SAFETY: ParsePatternNoCase wrote the tokens, the string is NUL-terminated and the caller is a process.
        crate::in_process() && unsafe { MatchPatternNoCase(self.as_raw(), patbuf.0.as_ptr(), str.as_ptr().cast()) } != 0
    }

    /// True when two locks are on partitions of one physical device, as
    /// far as DOS can tell (`SameDevice`).
    pub fn SameDevice(&self, lock1: &Lock<'_>, lock2: &Lock<'_>) -> bool {
        // SAFETY: both locks are held and the caller is a process.
        crate::in_process() && unsafe { SameDevice(self.as_raw(), lock1.lock, lock2.lock) } != 0
    }
}
