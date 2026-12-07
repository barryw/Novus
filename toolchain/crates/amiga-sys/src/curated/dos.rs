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
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if *self == Self::NOT_A_PROCESS {
            f.write_str("AmigaDOS called from a task that is not a process")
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

/// True when the caller is a DOS process, which every vector that sends a
/// packet requires.
fn in_process() -> bool {
    // SAFETY: ExecBase and its ThisTask are valid whenever a task runs.
    unsafe { (*(*crate::exec_base()).ThisTask).tc_Node.ln_Type == t::NT_PROCESS as u8 }
}

impl Library {
    /// The calling process, or the reason DOS cannot be called.
    fn process(&self) -> Result<(), Error> {
        if in_process() { Ok(()) } else { Err(Error::NOT_A_PROCESS) }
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
    pub fn Seek(&self, file: &File<'_>, position: t::LONG, from: SeekFrom) -> Result<t::LONG, Error> {
        self.process()?;
        // SAFETY: the file is open.
        let previous = unsafe { Seek(self.as_raw(), file.handle, position, from as t::LONG) };
        if previous < 0 { Err(self.failure()) } else { Ok(previous) }
    }

    /// The error code of the process's last failed DOS call (`IoErr`); zero
    /// when the caller is not a process.
    pub fn IoErr(&self) -> t::LONG {
        // SAFETY: the caller is a process.
        if in_process() { unsafe { IoErr(self.as_raw()) } } else { 0 }
    }

    /// Waits for `ticks` fiftieths of a second (`Delay`). Returns at once for
    /// zero, which the timer device of older systems does not handle, and
    /// when the caller is not a process.
    pub fn Delay(&self, ticks: u32) {
        if ticks != 0 && in_process() {
            // SAFETY: the caller is a process and the delay is not zero.
            unsafe { Delay(self.as_raw(), ticks.min(i32::MAX as u32) as t::LONG) };
        }
    }

    /// True when a character can be read from an interactive file within
    /// `micros` microseconds (`WaitForChar`).
    pub fn WaitForChar(&self, file: &File<'_>, micros: u32) -> bool {
        // SAFETY: the caller is a process and the file is open.
        in_process() && unsafe { WaitForChar(self.as_raw(), file.handle, micros.min(i32::MAX as u32) as t::LONG) } != 0
    }

    /// True when the file is a console or another interactive stream
    /// (`IsInteractive`).
    pub fn IsInteractive(&self, file: &File<'_>) -> bool {
        // SAFETY: the caller is a process and the file is open.
        in_process() && unsafe { IsInteractive(self.as_raw(), file.handle) } != 0
    }

    /// Sets a console's input mode (`SetMode`). The mode belongs to the
    /// console, not the program: whoever sets `Raw` must set `Cooked` again
    /// before exiting. Returns false if the file is not a console.
    pub fn SetMode(&self, file: &File<'_>, mode: ConsoleMode) -> bool {
        // SAFETY: the caller is a process and the file is open.
        in_process() && unsafe { SetMode(self.as_raw(), file.handle, mode as t::LONG) } != 0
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
