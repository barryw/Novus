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

/// A console's input mode, for the raw `SetMode` vector. [`Library::SetMode`]
/// sets `Raw` and puts `Cooked` back itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum ConsoleMode {
    /// Lines are edited by the console and delivered at Return.
    Cooked = 0,
    /// Each key is delivered at once and is not echoed.
    Raw = 1,
}

/// An open file. One returned by [`Library::Open`] is closed when dropped,
/// or when the program ends if it is forgotten (see [`crate::exit`]); one
/// returned by [`Library::Input`] or [`Library::Output`] belongs to the
/// process and is left open.
pub struct File<'a> {
    dos: core::marker::PhantomData<&'a Library>,
    handle: t::BPTR,
    /// The handle while this value owns it; none when it is borrowed.
    held: Option<crate::exit::Tracked<HeldFile>>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for File<'_> {
    fn drop(&mut self) {}
}

/// A file to close, listed by [`crate::exit`].
struct HeldFile {
    dos: Base,
    handle: t::BPTR,
}

impl Drop for HeldFile {
    fn drop(&mut self) {
        // SAFETY: the handle is this value's own, and any task may close a file.
        unsafe { Close(self.dos, self.handle) };
    }
}

impl<'a> File<'a> {
    /// Takes over a handle a vector returned, in `node`.
    fn own(dos: &'a Library, handle: t::BPTR, node: crate::exit::Reserved<HeldFile>) -> Self {
        // SAFETY: the value borrows `dos`, so it cannot outlive the handle's open.
        let held = unsafe { node.list(HeldFile { dos: dos.as_raw(), handle }, dos.parent()) };
        Self { dos: core::marker::PhantomData, handle, held: Some(held) }
    }

    /// Takes over a file handle obtained elsewhere. With no memory to list
    /// it the file is closed and the error is `ERROR_NO_FREE_STORE`.
    ///
    /// # Safety
    /// `handle` must be an open file handle nothing else closes.
    pub unsafe fn from_raw(dos: &'a Library, handle: t::BPTR) -> Result<Self, Error> {
        match crate::exit::Reserved::new() {
            Some(node) => Ok(Self::own(dos, handle, node)),
            None => {
                // SAFETY: the handle is the caller's to close.
                unsafe { Close(dos.as_raw(), handle) };
                Err(error(t::ERROR_NO_FREE_STORE))
            }
        }
    }

    /// Borrows a file handle something else owns; dropping the result
    /// leaves it open.
    ///
    /// # Safety
    /// `handle` must stay open while the result is used.
    pub unsafe fn borrowed(_dos: &'a Library, handle: t::BPTR) -> Self { Self { dos: core::marker::PhantomData, handle, held: None } }

    /// The file handle, for raw vector calls.
    pub fn as_raw(&self) -> t::BPTR { self.handle }

    /// Gives up the handle without closing it.
    ///
    /// # Safety
    /// Something must close the file: nothing does at exit.
    pub unsafe fn into_raw(self) -> t::BPTR {
        let (held, handle) = crate::exit::take!(self, held, handle);
        if let Some(held) = held {
            core::mem::forget(held.into_inner());
        }
        handle
    }
}

/// A console in raw mode, from [`Library::SetMode`]: each key is delivered
/// at once and is not echoed. The mode belongs to the console, not the
/// program, and would outlast it in the user's Shell window; dropping this
/// sets the console cooked again, and so does the program's end if it is
/// forgotten (see [`crate::exit`]), however the program ends. It holds the
/// file, which it lends as a [`File`], until then.
pub struct RawMode<'a> {
    // Before the file: the mode is set back while the file is still open.
    held: crate::exit::Tracked<HeldRawMode>,
    file: File<'a>,
}

// Keep the borrowed DOS handle alive until the tracked mode is released.
impl Drop for RawMode<'_> {
    fn drop(&mut self) {}
}

/// A console to set cooked again, listed by [`crate::exit`].
struct HeldRawMode {
    dos: Base,
    handle: t::BPTR,
}

impl Drop for HeldRawMode {
    fn drop(&mut self) {
        // A task that is not a process cannot send the packet.
        if crate::in_process() {
            // SAFETY: the handle is open: the owner drops this before its
            // file, and the program's end drops it before the file it names
            // as its parent, or while the process's own input, which
            // outlives the program, is open.
            unsafe { SetMode(self.dos, self.handle, ConsoleMode::Cooked as t::LONG) };
        }
    }
}

impl<'a> core::ops::Deref for RawMode<'a> {
    type Target = File<'a>;

    fn deref(&self) -> &File<'a> { &self.file }
}

impl<'a> RawMode<'a> {
    /// Sets the console cooked again and gives the file back, for
    /// [`Library::Close`].
    pub fn into_file(self) -> File<'a> {
        let (held, file) = crate::exit::take!(self, held, file);
        drop(held);
        file
    }
}

/// A lock on a file or directory, released when dropped, or when the
/// program ends if it is forgotten (see [`crate::exit`]).
pub struct Lock<'a> {
    dos: core::marker::PhantomData<&'a Library>,
    lock: t::BPTR,
    /// The lock while this value owns it; none when it is borrowed.
    held: Option<crate::exit::Tracked<HeldLock>>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for Lock<'_> {
    fn drop(&mut self) {}
}

/// A lock to release, listed by [`crate::exit`].
struct HeldLock {
    dos: Base,
    lock: t::BPTR,
}

impl Drop for HeldLock {
    fn drop(&mut self) {
        // SAFETY: the lock is this value's own, and any task may release a lock.
        unsafe { UnLock(self.dos, self.lock) };
    }
}

impl<'a> Lock<'a> {
    /// Takes over a lock a vector returned. With no memory to list it the
    /// lock is released and the error is `ERROR_NO_FREE_STORE`.
    fn own(dos: &'a Library, lock: t::BPTR) -> Result<Self, Error> {
        // SAFETY: the value borrows `dos`, so it cannot outlive the handle's open.
        match unsafe { crate::exit::Tracked::with_parent(HeldLock { dos: dos.as_raw(), lock }, dos.parent()) } {
            Ok(held) => Ok(Self { dos: core::marker::PhantomData, lock, held: Some(held) }),
            Err(_) => Err(error(t::ERROR_NO_FREE_STORE)),
        }
    }

    /// Takes over a lock obtained elsewhere. With no memory to list it the
    /// lock is released and the error is `ERROR_NO_FREE_STORE`.
    ///
    /// # Safety
    /// `lock` must be a lock nothing else releases.
    pub unsafe fn from_raw(dos: &'a Library, lock: t::BPTR) -> Result<Self, Error> { Self::own(dos, lock) }

    /// Borrows a lock something else owns, such as one in a Workbench
    /// argument; dropping the result leaves it held.
    ///
    /// # Safety
    /// `lock` must stay held while the result is used.
    pub unsafe fn borrowed(_dos: &'a Library, lock: t::BPTR) -> Self { Self { dos: core::marker::PhantomData, lock, held: None } }

    /// The lock, for raw vector calls.
    pub fn as_raw(&self) -> t::BPTR { self.lock }

    /// Gives up the lock without releasing it.
    ///
    /// # Safety
    /// Something must release the lock: nothing does at exit.
    pub unsafe fn into_raw(self) -> t::BPTR {
        let (held, lock) = crate::exit::take!(self, held, lock);
        if let Some(held) = held {
            core::mem::forget(held.into_inner());
        }
        lock
    }
}

/// What a process's `pr_WindowPtr` was, put back when the call that changed
/// it returns, or when the program ends inside that call (see
/// [`crate::exit`]). A command runs in the Shell's process, and the Shell
/// would show its next requester on a window the command has closed.
struct HeldWindowPtr {
    process: *mut t::Process,
    saved: t::APTR,
    /// The guard listed before this one in [`WINDOW_GUARDS`].
    next: *mut HeldWindowPtr,
}

/// Every [`HeldWindowPtr`] in its node, newest first, so that a window that
/// closes is taken out of the values they put back. Changed only under Forbid.
static mut WINDOW_GUARDS: *mut HeldWindowPtr = core::ptr::null_mut();

impl Drop for HeldWindowPtr {
    fn drop(&mut self) {
        let exec = crate::exec_base();
        let me: *mut HeldWindowPtr = self;
        // SAFETY: the guards are linked and unlinked under Forbid, each while
        // its node lives. The field is the process's own, so it is put back
        // only by that process: at exit the main task, and a thread that set
        // it is gone with its process.
        unsafe {
            crate::exec::Forbid(exec);
            let mut link = &raw mut WINDOW_GUARDS;
            while !(*link).is_null() {
                if *link == me {
                    *link = self.next;
                    break;
                }
                link = &raw mut (**link).next;
            }
            crate::exec::Permit(exec);
            if crate::exec::FindTask(exec, core::ptr::null()) == self.process.cast() {
                (*self.process).pr_WindowPtr = self.saved;
            }
        }
    }
}

/// Runs `run` with the requesters AmigaDOS raises for this process, such
/// as "Please insert volume", switched off (`pr_WindowPtr` -1): the call
/// that would have asked the user fails instead. The process's own setting
/// is put back afterwards. A task that is not a process gets no such
/// requesters, and `run` just runs.
///
/// ```no_run
/// let dos = amiga_sys::Dos::open(37)?;
/// let found = amiga_sys::dos::without_requesters(|| dos.Lock(c"ENVARC:", amiga_sys::dos::Access::Read).is_ok());
/// # Ok::<(), Box<dyn core::error::Error>>(())
/// ```
pub fn without_requesters<R>(run: impl FnOnce() -> R) -> R {
    with_window_ptr(usize::MAX as t::APTR, run)
}

/// Runs `run` with the requesters AmigaDOS raises for this process shown on
/// the screen of `window`, not the Workbench screen (`pr_WindowPtr`). The
/// window is lent to `run`, and the process's own setting is put back
/// afterwards; should `run` close the window, putting another in its place,
/// the requesters go back to the Workbench screen. A task that is not a
/// process gets no such requesters, and `run` just runs.
pub fn requesters_on<'w, R>(
    window: &mut crate::intuition::Window<'w>,
    run: impl FnOnce(&mut crate::intuition::Window<'w>) -> R,
) -> R {
    with_window_ptr(window.as_raw().as_ptr().cast(), || run(window))
}

/// Points the calling process's requesters back at the Workbench screen
/// when they are on `window`, which is closing: now, and when a
/// [`requesters_on`] or [`without_requesters`] that is still running puts
/// back the value it found.
pub fn forget_window(window: t::APTR) {
    if crate::in_process() {
        let exec = crate::exec_base();
        // SAFETY: the calling task is a process, so its Task starts a Process,
        // whose `pr_WindowPtr` it alone uses. The guards are walked under
        // Forbid, while each is linked and its node lives.
        unsafe {
            let process = (*exec).ThisTask.cast::<t::Process>();
            crate::exec::Forbid(exec);
            let mut guard = WINDOW_GUARDS;
            while !guard.is_null() {
                if (*guard).process == process && (*guard).saved == window {
                    (*guard).saved = core::ptr::null_mut();
                }
                guard = (*guard).next;
            }
            crate::exec::Permit(exec);
            if (*process).pr_WindowPtr == window {
                (*process).pr_WindowPtr = core::ptr::null_mut();
            }
        }
    }
}

/// Runs `run` with the calling process's `pr_WindowPtr` set to `to`, which
/// must stay -1 or an open window until `run` returns. With no memory to
/// list the old value for the program's end, the field is left as it is:
/// a requester then shows where it would have without this call.
fn with_window_ptr<R>(to: t::APTR, run: impl FnOnce() -> R) -> R {
    if !crate::in_process() {
        return run();
    }
    let Some(node) = crate::exit::Reserved::new() else { return run() };
    let exec = crate::exec_base();
    // SAFETY: the calling task is a process, so its Task starts a Process,
    // whose `pr_WindowPtr` it alone uses. The guard names no parent. It is
    // linked under Forbid once in its node, where it stays until dropped.
    let _restore = unsafe {
        let process = (*exec).ThisTask.cast::<t::Process>();
        let saved = core::mem::replace(&mut (*process).pr_WindowPtr, to);
        let mut held = node.list(HeldWindowPtr { process, saved, next: core::ptr::null_mut() }, crate::exit::Parent::NONE);
        crate::exec::Forbid(exec);
        held.next = WINDOW_GUARDS;
        WINDOW_GUARDS = &mut *held;
        crate::exec::Permit(exec);
        held
    };
    run()
}

unsafe extern "C" {
    /// The error a program's startup code answers `ACTION_STARTUP` with when
    /// a handler ends before taking that packet; zero once it is taken.
    /// Resident startups do not define it.
    static mut __amiga_startup_refusal: t::LONG;
}

/// Takes the `ACTION_STARTUP` packet, the first DOS sends a handler: the
/// first packet a handler program (linked with `--handler`) takes must be
/// taken with this, not [`WaitPkt`].
///
/// A handler that ends before it has taken the packet, as one that cannot
/// start does, has the startup code answer it with `DOSFALSE` and an error,
/// so that DOS does not wait for it. This tells the startup code that the
/// packet is taken: the handler now answers it with [`ReplyPkt`]. Taken
/// with [`WaitPkt`] instead, the startup code at the program's end waits
/// for a startup packet that never comes, and the handler never ends.
///
/// # Safety
/// As [`WaitPkt`]: the caller must be the handler's process, and every
/// message that can arrive at its `pr_MsgPort` must be a DOS packet. The
/// program must be linked with `--handler`, whose startup code defines
/// what this writes, and must not have taken `ACTION_STARTUP` before.
#[inline]
pub unsafe fn take_startup_packet(dos: Base) -> *mut t::DosPacket {
    // SAFETY: the caller's contract. The startup code wrote the refusal
    // before `main`, and only this process reads it, at its end.
    unsafe {
        let packet = WaitPkt(dos);
        if !packet.is_null() {
            (&raw mut __amiga_startup_refusal).write_volatile(0);
        }
        packet
    }
}

/// The current directory a process had before [`Library::CurrentDir`],
/// made current again when its scope ends, or when the program ends inside
/// it (see [`crate::exit`]). A command runs in the Shell's process, whose
/// current directory must not be left a lock the command releases.
struct HeldCurrentDir {
    dos: Base,
    task: *mut t::Task,
    previous: t::BPTR,
}

impl Drop for HeldCurrentDir {
    fn drop(&mut self) {
        // SAFETY: `previous` is the lock CurrentDir handed back, which the
        // process still owns. The current directory is the process's own, so
        // only that process puts it back: at exit the main task, and a thread
        // that changed it is gone with its process.
        unsafe {
            if crate::exec::FindTask(crate::exec_base(), core::ptr::null()) == self.task {
                CurrentDir(self.dos, self.previous);
            }
        }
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
        (!handle.is_null()).then_some(File { dos: core::marker::PhantomData, handle, held: None })
    }

    /// The process's output file handle (`Output`), if it has one. It is not
    /// closed when dropped.
    pub fn Output(&self) -> Option<File<'_>> {
        self.process().ok()?;
        // SAFETY: the caller is a process; its output handle outlives the call.
        let handle = unsafe { Output(self.as_raw()) };
        (!handle.is_null()).then_some(File { dos: core::marker::PhantomData, handle, held: None })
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
        let node = crate::exit::Reserved::new().ok_or(error(t::ERROR_NO_FREE_STORE))?;
        // SAFETY: the name is NUL-terminated and the caller is a process.
        let handle = unsafe { Open(self.as_raw(), name.as_ptr().cast(), mode as t::LONG) };
        if handle.is_null() { Err(self.failure()) } else { Ok(File::own(self, handle, node)) }
    }

    /// Closes a file (`Close`) and reports whether buffered data was written.
    /// A file the process owns, from `Input` or `Output`, is left open.
    pub fn Close(&self, file: File<'_>) -> Result<(), Error> {
        let Some(held) = crate::exit::take!(file, held) else { return Ok(()) };
        let held = core::mem::ManuallyDrop::new(held.into_inner());
        // SAFETY: Open returned the handle, which is no longer listed or closed when dropped.
        if unsafe { Close(self.as_raw(), held.handle) } != 0 { Ok(()) } else { Err(self.failure()) }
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

    /// Sets a console to raw mode (`SetMode`) until the result is dropped,
    /// or the program ends: see [`RawMode`]. Gives the file back when it is
    /// not a console, or with no memory to list the mode for the program's
    /// end.
    ///
    /// ```no_run
    /// let dos = amiga_sys::Dos::open(37)?;
    /// if let Some(Ok(raw)) = dos.Input().map(|input| dos.SetMode(input)) {
    ///     let mut key = [0u8];
    ///     let read = dos.Read(&raw, &mut key)?;
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn SetMode<'a>(&'a self, file: File<'a>) -> Result<RawMode<'a>, File<'a>> {
        let Some(node) = crate::exit::Reserved::new() else { return Err(file) };
        // SAFETY: the caller is a process and the file is open with a handler.
        if self.handled(&file).is_err() || unsafe { SetMode(self.as_raw(), file.handle, ConsoleMode::Raw as t::LONG) } == 0 {
            return Err(file);
        }
        let parent = match &file.held {
            Some(held) => held.parent(),
            None => self.parent(),
        };
        // SAFETY: the result holds the file and borrows `self`, so it
        // outlives neither owner.
        let held = unsafe { node.list(HeldRawMode { dos: self.as_raw(), handle: file.handle }, parent) };
        Ok(RawMode { held, file })
    }

    /// Locks a file or directory (`Lock`). The lock is released when the
    /// result is dropped.
    pub fn Lock(&self, name: &core::ffi::CStr, access: Access) -> Result<Lock<'_>, Error> {
        self.process()?;
        // SAFETY: the name is NUL-terminated and the caller is a process.
        let lock = unsafe { Lock(self.as_raw(), name.as_ptr().cast(), access as t::LONG) };
        if lock.is_null() { Err(self.failure()) } else { Lock::own(self, lock) }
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

/// A DOS object from [`Library::AllocDosObject`], freed when dropped, or
/// when the program ends if it is forgotten (see [`crate::exit`]). It is
/// reached through its pointer.
pub struct DosObject<'a> {
    dos: core::marker::PhantomData<&'a Library>,
    kind: DosObjectType,
    object: core::ptr::NonNull<core::ffi::c_void>,
    held: crate::exit::Tracked<HeldDosObject>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for DosObject<'_> {
    fn drop(&mut self) {}
}

/// A DOS object to free, listed by [`crate::exit`].
struct HeldDosObject {
    dos: Base,
    kind: t::ULONG,
    object: *mut core::ffi::c_void,
}

impl Drop for HeldDosObject {
    fn drop(&mut self) {
        // SAFETY: AllocDosObject returned this object for this type, nothing
        // else frees it, and any task may free it.
        unsafe { FreeDosObject(self.dos, self.kind, self.object) };
    }
}

impl<'a> DosObject<'a> {
    /// Takes over an object obtained elsewhere. With no memory to list it
    /// the object is freed and the result is `None`.
    ///
    /// # Safety
    /// `object` must have come from `AllocDosObject` with the type `kind`
    /// names, be in use by nothing else, and be freed by nothing else.
    pub unsafe fn from_raw(dos: &'a Library, kind: DosObjectType, object: core::ptr::NonNull<core::ffi::c_void>) -> Option<Self> {
        let state = HeldDosObject { dos: dos.as_raw(), kind: kind as t::ULONG, object: object.as_ptr() };
        // SAFETY: the value borrows `dos`; an unlisted state frees the object when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, dos.parent()) }.ok()?;
        Some(Self { dos: core::marker::PhantomData, kind, object, held })
    }

    /// The object, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<core::ffi::c_void> { self.object }

    /// The type it was allocated as.
    pub fn kind(&self) -> DosObjectType { self.kind }

    /// Gives up the object without freeing it.
    ///
    /// # Safety
    /// Something must free the object: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<core::ffi::c_void> {
        let (held, object) = crate::exit::take!(self, held, object);
        core::mem::forget(held.into_inner());
        object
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
/// arrays its result array points to are freed when this is dropped, or
/// when the program ends if it is forgotten (see [`crate::exit`]).
pub struct Args<'a> {
    dos: core::marker::PhantomData<&'a Library>,
    args: core::ptr::NonNull<t::RDArgs>,
    held: crate::exit::Tracked<HeldArgs>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for Args<'_> {
    fn drop(&mut self) {}
}

/// Parsed arguments to free, listed by [`crate::exit`].
struct HeldArgs {
    dos: Base,
    args: *mut t::RDArgs,
}

impl Drop for HeldArgs {
    fn drop(&mut self) {
        // SAFETY: ReadArgs returned and allocated this RDArgs, nothing else
        // frees it, and any task may free it.
        unsafe { FreeArgs(self.dos, self.args) };
    }
}

impl<'a> Args<'a> {
    /// Takes over the result of a raw `ReadArgs` call. With no memory to
    /// list it the arguments are freed and the error is
    /// `ERROR_NO_FREE_STORE`.
    ///
    /// # Safety
    /// `args` must be what `ReadArgs` returned when it allocated the `RDArgs`
    /// itself, and nothing else may pass it to `FreeArgs`.
    pub unsafe fn from_raw(dos: &'a Library, args: core::ptr::NonNull<t::RDArgs>) -> Result<Self, Error> {
        let state = HeldArgs { dos: dos.as_raw(), args: args.as_ptr() };
        // SAFETY: the value borrows `dos`; an unlisted state frees the arguments when dropped.
        match unsafe { crate::exit::Tracked::with_parent(state, dos.parent()) } {
            Ok(held) => Ok(Self { dos: core::marker::PhantomData, args, held }),
            Err(_) => Err(error(t::ERROR_NO_FREE_STORE)),
        }
    }

    /// Takes over what a raw `ReadArgs` call attached to `object`, an
    /// `RDArgs` the caller allocated and set up with a source, flags or
    /// help, whether the call succeeded or failed: `FreeArgs` frees that
    /// and leaves the `RDArgs` itself to `object`, which this borrows. With
    /// no memory to list it, it is freed now and the error is
    /// `ERROR_NO_FREE_STORE`, so the array the call filled must not be read.
    ///
    /// # Safety
    /// `object` must be a [`DosObjectType::RdArgs`] that a raw `ReadArgs`
    /// was given, and nothing else may pass it to `FreeArgs`.
    pub unsafe fn from_object(object: &'a DosObject<'_>) -> Result<Self, Error> {
        let args = object.object.cast::<t::RDArgs>();
        let state = HeldArgs { dos: object.held.dos, args: args.as_ptr() };
        // SAFETY: the value borrows `object`, which frees the arguments first
        // if it is dropped while they are listed; an unlisted state frees
        // them when dropped.
        match unsafe { crate::exit::Tracked::with_parent(state, object.held.parent()) } {
            Ok(held) => Ok(Self { dos: core::marker::PhantomData, args, held }),
            Err(_) => Err(error(t::ERROR_NO_FREE_STORE)),
        }
    }

    /// The `RDArgs`, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::RDArgs> { self.args }

    /// Gives up the arguments without freeing them.
    ///
    /// # Safety
    /// Something must free the arguments: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::RDArgs> {
        let (held, args) = crate::exit::take!(self, held, args);
        core::mem::forget(held.into_inner());
        args
    }
}

/// A program loaded by [`Library::LoadSeg`], unloaded when dropped, or when
/// the program ends if it is forgotten (see [`crate::exit`]). Code in it
/// that is to run on after that, as a process started from it, needs
/// [`SegList::into_raw`].
pub struct SegList<'a> {
    dos: core::marker::PhantomData<&'a Library>,
    list: t::BPTR,
    held: crate::exit::Tracked<HeldSegList>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for SegList<'_> {
    fn drop(&mut self) {}
}

/// A program to unload, listed by [`crate::exit`].
struct HeldSegList {
    dos: Base,
    list: t::BPTR,
}

impl Drop for HeldSegList {
    fn drop(&mut self) {
        // SAFETY: LoadSeg returned this list, nothing else unloads it, no
        // code in it runs, and any task may unload it.
        unsafe { UnLoadSeg(self.dos, self.list) };
    }
}

impl<'a> SegList<'a> {
    /// Takes over a segment list obtained elsewhere. With no memory to list
    /// it the program is unloaded and the error is `ERROR_NO_FREE_STORE`.
    ///
    /// # Safety
    /// `list` must be a segment list from `LoadSeg` that nothing else
    /// unloads, and no code in it may run when this value is dropped.
    pub unsafe fn from_raw(dos: &'a Library, list: t::BPTR) -> Result<Self, Error> {
        // SAFETY: the value borrows `dos`; an unlisted state unloads the program when dropped.
        match unsafe { crate::exit::Tracked::with_parent(HeldSegList { dos: dos.as_raw(), list }, dos.parent()) } {
            Ok(held) => Ok(Self { dos: core::marker::PhantomData, list, held }),
            Err(_) => Err(error(t::ERROR_NO_FREE_STORE)),
        }
    }

    /// The segment list, for raw vector calls. Code in it must not be
    /// running when this value is dropped.
    pub fn as_raw(&self) -> t::BPTR { self.list }

    /// Gives up the segment list without unloading it.
    ///
    /// # Safety
    /// Something must unload the program: nothing does at exit.
    pub unsafe fn into_raw(self) -> t::BPTR {
        let (held, list) = crate::exit::take!(self, held, list);
        core::mem::forget(held.into_inner());
        list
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
        if lock.is_null() { Err(self.failure()) } else { Lock::own(self, lock) }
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
    /// directory (`CurrentDir`), and puts the previous one back afterwards,
    /// or when the program ends inside `scope` (see [`crate::exit`]). The
    /// NDK vector exchanges two locks and leaves the caller to keep both
    /// alive and restore the first; this method does that.
    pub fn CurrentDir<R>(&self, lock: &Lock<'_>, scope: impl FnOnce() -> R) -> Result<R, Error> {
        self.process()?;
        let node = crate::exit::Reserved::new().ok_or(error(t::ERROR_NO_FREE_STORE))?;
        // SAFETY: the lock is held for the whole call and the caller is a
        // process. The guard is dropped before this returns, while `self`
        // and the lock are borrowed.
        let _restore = unsafe {
            let previous = CurrentDir(self.as_raw(), lock.lock);
            let task = crate::exec::FindTask(crate::exec_base(), core::ptr::null());
            node.list(HeldCurrentDir { dos: self.as_raw(), task, previous }, self.parent())
        };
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
        // SAFETY: LoadSeg returned the list, which nothing else unloads.
        if list.is_null() { Err(self.failure()) } else { unsafe { SegList::from_raw(self, list) } }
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
    /// `None` for the root of a filing system. An error when the caller is
    /// not a process or there is no memory for the result.
    pub fn ParentDir(&self, lock: &Lock<'_>) -> Result<Option<Lock<'_>>, Error> {
        self.process()?;
        // SAFETY: the lock is held and the caller is a process.
        let parent = unsafe { ParentDir(self.as_raw(), lock.lock) };
        if parent.is_null() { Ok(None) } else { Lock::own(self, parent).map(Some) }
    }

    /// Allocates a DOS object with no tags (`AllocDosObject`). It is freed
    /// when the result is dropped.
    pub fn AllocDosObject(&self, type_: DosObjectType) -> Option<DosObject<'_>> {
        let object = core::ptr::NonNull::new(self.alloc_object(type_))?;
        // SAFETY: AllocDosObject returned the object for this type, and nothing else has it.
        unsafe { DosObject::from_raw(self, type_, object) }
    }

    /// A DOS object with no tags from the raw `AllocDosObject`, or NULL.
    fn alloc_object(&self, type_: DosObjectType) -> *mut core::ffi::c_void {
        let tags = t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 };
        // SAFETY: the type is one dos/dos.h defines and the tag list is empty and terminated.
        unsafe { AllocDosObject(self.as_raw(), type_ as t::ULONG, &tags) }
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
        let Some(node) = crate::exit::Reserved::new() else { return Err((error(t::ERROR_NO_FREE_STORE), lock)) };
        // SAFETY: the lock is held and the caller is a process.
        let handle = unsafe { OpenFromLock(self.as_raw(), lock.lock) };
        if handle.is_null() {
            return Err((self.failure(), lock));
        }
        // SAFETY: the file owns the lock now, and closing it releases the lock.
        unsafe { lock.into_raw() };
        Ok(File::own(self, handle, node))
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
        // Taken first: freeing the arguments after a success would leave `array` pointing at freed memory.
        let node = crate::exit::Reserved::new().ok_or(error(t::ERROR_NO_FREE_STORE))?;
        // SAFETY: the template is NUL-terminated with the modifiers the Autodoc defines and at most one `/M`, `array` has an entry for each of its options, DOS allocates the RDArgs, and the caller is a process with input and output streams.
        let args = unsafe { ReadArgs(self.as_raw(), arg_template.as_ptr().cast(), array.as_mut_ptr(), core::ptr::null_mut()) };
        let args = core::ptr::NonNull::new(args).ok_or_else(|| self.failure())?;
        // SAFETY: the value borrows `self`, so it cannot outlive the handle's open.
        let held = unsafe { node.list(HeldArgs { dos: self.as_raw(), args: args.as_ptr() }, self.parent()) };
        Ok(Args { dos: core::marker::PhantomData, args, held })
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

/// Cleared public memory from `AllocVec`, or NULL.
fn alloc_vec(size: usize) -> *mut u8 {
    if size > i32::MAX as usize {
        return core::ptr::null_mut();
    }
    // SAFETY: AllocVec takes any size and these requirements.
    unsafe { crate::exec::AllocVec(crate::exec_base(), size.max(1) as t::ULONG, t::MEMF_PUBLIC | t::MEMF_CLEAR).cast() }
}

/// Frees memory from [`alloc_vec`]; NULL is accepted.
///
/// # Safety
/// `memory` must be NULL or a block from `alloc_vec` that is not used again.
unsafe fn free_vec(memory: *mut u8) {
    // SAFETY: AllocVec returned this block, or it is NULL, which FreeVec accepts.
    unsafe { crate::exec::FreeVec(crate::exec_base(), memory.cast()) };
}

/// The DOS list flags that name kinds of entry.
const LDF_KINDS: t::ULONG = t::LDF_DEVICES | t::LDF_VOLUMES | t::LDF_ASSIGNS;

/// The DOS list flags that say how the list is locked.
const LDF_ACCESS: t::ULONG = t::LDF_READ | t::LDF_WRITE;

/// How many [`DosListLock`]s the program holds. While it holds one, the
/// methods that change assigns refuse: called by the task that holds the
/// lock they would wait for it for ever, or free an entry it still reads.
static DOS_LIST_LOCKS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// The DOS list of devices, volumes and assigns, locked by
/// [`Library::LockDosList`] or [`Library::AttemptLockDosList`] and unlocked
/// when dropped.
///
/// While the list is locked nothing may be called that waits for a handler:
/// no `Lock`, `Open`, `Info`, `NameFromLock`, no requester, and nothing in
/// another library that reads a file. The handler may be waiting for the
/// list, and then neither ever continues; on current systems task switching
/// is forbidden as well. So an entry offers only copies of what the list
/// itself holds: copy the names out, drop this, then ask the handlers.
pub struct DosListLock<'a> {
    dos: &'a Library,
    head: core::ptr::NonNull<t::DosList>,
    held: crate::exit::Tracked<HeldDosList>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for DosListLock<'_> {
    fn drop(&mut self) {}
}

/// A lock on the DOS list to undo, listed by [`crate::exit`].
struct HeldDosList {
    dos: Base,
    flags: t::ULONG,
    locker: *mut t::Task,
}

impl Drop for HeldDosList {
    fn drop(&mut self) {
        DOS_LIST_LOCKS.fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
        // SAFETY: `locker` locked the list with these flags once for this value.
        unsafe { unlock_dos_list_of(self.dos, self.flags, self.locker) };
    }
}

/// Unlocks the DOS list (`UnLockDosList`) for a lock that `locker` took.
/// LockDosList forbids in the task that locks, and UnLockDosList permits in
/// the task that unlocks. At exit the main task unlocks what a thread that
/// has ended still held, the only way the list is ever free again; that
/// thread's Forbid ended with it, so the main task forbids first. Otherwise
/// its count would end below where it started, and its next Forbid (exec's
/// own in CloseLibrary or ObtainSemaphore among them) would forbid nothing.
///
/// # Safety
/// `locker` must have locked the list with `flags`, and nothing else may
/// undo that lock.
pub unsafe fn unlock_dos_list_of(dos: Base, flags: t::ULONG, locker: *mut t::Task) {
    // SAFETY: ExecBase is valid; the Forbid is the one the Permit below
    // gives back, in place of the locker's.
    unsafe {
        if (*crate::exec_base()).ThisTask != locker {
            crate::exec::Forbid(crate::exec_base());
        }
        UnLockDosList(dos, flags);
    }
}

impl<'a> DosListLock<'a> {
    /// Counts a lock that is held, and lists it in `node`.
    fn held(dos: &'a Library, flags: t::ULONG, head: core::ptr::NonNull<t::DosList>, node: crate::exit::Reserved<HeldDosList>) -> Self {
        DOS_LIST_LOCKS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        // SAFETY: ExecBase is valid; ThisTask is the task that locked.
        let locker = unsafe { (*crate::exec_base()).ThisTask };
        // SAFETY: the value borrows `dos`, so it cannot outlive the handle's open.
        let held = unsafe { node.list(HeldDosList { dos: dos.as_raw(), flags, locker }, dos.parent()) };
        Self { dos, head, held }
    }

    /// Takes over a lock on the DOS list obtained elsewhere, which this
    /// value then undoes. With no memory to list it the list is unlocked
    /// and the result is `None`.
    ///
    /// # Safety
    /// `head` must be what `LockDosList` or a successful
    /// `AttemptLockDosList` returned for `flags`, in the calling task, and
    /// nothing else may undo that call.
    pub unsafe fn from_raw(dos: &'a Library, flags: t::ULONG, head: core::ptr::NonNull<t::DosList>) -> Option<Self> {
        match crate::exit::Reserved::new() {
            Some(node) => Some(Self::held(dos, flags, head, node)),
            None => {
                // SAFETY: the caller locked the list with these flags.
                unsafe { UnLockDosList(dos.as_raw(), flags) };
                None
            }
        }
    }

    /// What `LockDosList` returned, for raw vector calls. It is not an entry.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::DosList> { self.head }

    /// The flags the list was locked with, which `UnLockDosList` needs.
    pub fn flags(&self) -> t::ULONG { self.held.flags }

    /// Gives up the lock without undoing it: the list stays locked until
    /// the raw `UnLockDosList` is called with [`DosListLock::flags`].
    ///
    /// # Safety
    /// Something must unlock the list: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::DosList> {
        DOS_LIST_LOCKS.fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
        let (held, head) = crate::exit::take!(self, held, head);
        core::mem::forget(held.into_inner());
        head
    }

    /// Every entry of the kinds in `flags`, first to last, as repeated
    /// [`Library::NextDosEntry`] calls give them. None for kinds that are
    /// not locked.
    pub fn entries(&self, flags: t::ULONG) -> DosEntries<'_> { DosEntries { list: self, at: None, flags } }
}

/// The entries of a locked DOS list, from [`DosListLock::entries`].
pub struct DosEntries<'l> {
    list: &'l DosListLock<'l>,
    at: Option<DosEntry<'l>>,
    /// Zero once the last entry has been given.
    flags: t::ULONG,
}

impl<'l> Iterator for DosEntries<'l> {
    type Item = DosEntry<'l>;

    fn next(&mut self) -> Option<DosEntry<'l>> {
        self.at = self.list.dos.NextDosEntry(self.list, self.at, self.flags);
        if self.at.is_none() {
            self.flags = 0;
        }
        self.at
    }
}

/// What an entry of the DOS list is: its `dol_Type`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum DosEntryType {
    /// `DLT_DEVICE`: a device, such as `DF0`.
    Device = t::DLT_DEVICE as i32,
    /// `DLT_DIRECTORY`: an assign to one or more locked directories.
    Directory = t::DLT_DIRECTORY as i32,
    /// `DLT_VOLUME`: a volume, in a drive or not.
    Volume = t::DLT_VOLUME as i32,
    /// `DLT_LATE`: an assign to a path that is locked when first used, and
    /// is a `Directory` from then on.
    Late = t::DLT_LATE as i32,
    /// `DLT_NONBINDING`: an assign to a path that is looked up at each use.
    NonBinding = t::DLT_NONBINDING as i32,
}

/// An entry of the DOS list, valid while the list stays locked. Its methods
/// copy out of the list and call no handler; see [`DosListLock`].
#[derive(Clone, Copy)]
pub struct DosEntry<'l> {
    entry: core::ptr::NonNull<t::DosList>,
    list: core::marker::PhantomData<&'l DosListLock<'l>>,
}

impl<'l> DosEntry<'l> {
    /// The entry, for raw vector calls. It may be read while the list is
    /// locked and changed only under `LDF_WRITE`.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::DosList> { self.entry }

    /// What the entry is; `None` for a type `dos/dosextens.h` does not
    /// define, `DLT_PRIVATE` included.
    pub fn entry_type(&self) -> Option<DosEntryType> {
        // SAFETY: the entry is on the list, which is locked for `'l`.
        Some(match unsafe { (*self.entry.as_ptr()).dol_Type } as u32 {
            t::DLT_DEVICE => DosEntryType::Device,
            t::DLT_DIRECTORY => DosEntryType::Directory,
            t::DLT_VOLUME => DosEntryType::Volume,
            t::DLT_LATE => DosEntryType::Late,
            t::DLT_NONBINDING => DosEntryType::NonBinding,
            _ => return None,
        })
    }

    /// Copies the entry's name (`dol_Name`, a BSTR), without a colon, into
    /// `buffer` and returns the part filled: all of the name, at most 255
    /// bytes, or as much as fits.
    pub fn name<'b>(&self, buffer: &'b mut [u8]) -> &'b [u8] {
        // SAFETY: the entry is on the list, which is locked for `'l`.
        let name = unsafe { (*self.entry.as_ptr()).dol_Name };
        if name.is_null() {
            return &buffer[..0];
        }
        // SAFETY: a BSTR is a length byte and that many characters, which the entry keeps while it is on the list.
        let length = usize::from(unsafe { name.to_ptr().read() }).min(buffer.len());
        // SAFETY: `length` bytes follow the length byte and fit in `buffer`, which the list does not overlap.
        unsafe { core::ptr::copy_nonoverlapping(name.to_ptr().add(1), buffer.as_mut_ptr(), length) };
        &buffer[..length]
    }

    /// The message port of the entry's handler (`dol_Task`): `None` for a
    /// device whose handler has not been started and for a volume that is
    /// not in a drive. The port is not kept alive by the lock on the list.
    pub fn task(&self) -> Option<core::ptr::NonNull<t::MsgPort>> {
        // SAFETY: the entry is on the list, which is locked for `'l`.
        core::ptr::NonNull::new(unsafe { (*self.entry.as_ptr()).dol_Task })
    }

    /// When a volume was created (`dol_VolumeDate`); `None` for an entry
    /// that is not a volume.
    pub fn volume_date(&self) -> Option<t::DateStamp> {
        // SAFETY: the entry is on the list, which is locked for `'l`, and a volume's `dol_misc` is `dol_volume`.
        (self.entry_type() == Some(DosEntryType::Volume)).then(|| unsafe { (*self.entry.as_ptr()).dol_misc.dol_volume.dol_VolumeDate })
    }

    /// A volume's `dol_DiskType`, such as `ID_DOS_DISK`; `None` for an
    /// entry that is not a volume. Many filing systems leave it zero:
    /// `Info` gives the type for certain, after the list is unlocked.
    pub fn disk_type(&self) -> Option<t::LONG> {
        // SAFETY: the entry is on the list, which is locked for `'l`, and a volume's `dol_misc` is `dol_volume`.
        (self.entry_type() == Some(DosEntryType::Volume)).then(|| unsafe { (*self.entry.as_ptr()).dol_misc.dol_volume.dol_DiskType })
    }

    /// Copies the path of a late or non-binding assign (`dol_AssignName`)
    /// into `buffer` and returns the part filled, cut short if it does not
    /// fit; `None` for any other entry.
    pub fn assign_name<'b>(&self, buffer: &'b mut [u8]) -> Option<&'b [u8]> {
        if !matches!(self.entry_type(), Some(DosEntryType::Late | DosEntryType::NonBinding)) {
            return None;
        }
        // SAFETY: the entry is on the list, which is locked for `'l`, and for these types `dol_misc` is `dol_assign`.
        let name = unsafe { (*self.entry.as_ptr()).dol_misc.dol_assign.dol_AssignName };
        let mut length = 0;
        // SAFETY: the path is NULL or a NUL-terminated string the entry keeps while it is on the list; reading stops at its NUL.
        while !name.is_null() && length < buffer.len() && unsafe { name.add(length).read() } != 0 {
            // SAFETY: as above; this byte was just read.
            buffer[length] = unsafe { name.add(length).read() };
            length += 1;
        }
        Some(&buffer[..length])
    }

    /// Copies the locks of an assign to directories into `buffer`, as many
    /// as fit: `dol_Lock`, then the `al_Lock` of each `AssignList` of a
    /// multi-directory assign. Returns how many the assign has; zero for
    /// any other entry. The locks are the assign's: they are numbers to
    /// show or compare, not locks to use.
    pub fn locks(&self, buffer: &mut [t::BPTR]) -> usize {
        if self.entry_type() != Some(DosEntryType::Directory) {
            return 0;
        }
        // SAFETY: the entry is on the list, which is locked for `'l`, and a directory assign's `dol_misc` is `dol_assign`.
        let (first, mut more) = unsafe { ((*self.entry.as_ptr()).dol_Lock, (*self.entry.as_ptr()).dol_misc.dol_assign.dol_List) };
        let mut count = 0;
        let mut put = |lock| {
            if let Some(slot) = buffer.get_mut(count) {
                *slot = lock;
            }
            count += 1;
        };
        put(first);
        while !more.is_null() {
            // SAFETY: the assign's list is `AssignList`s linked through `al_Next` and ended by NULL, unchanged while the list is locked.
            unsafe {
                put((*more).al_Lock);
                more = (*more).al_Next;
            }
        }
        count
    }
}

/// How [`Library::StartNotify`] tells of a change.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum NotifyBy {
    /// `NRF_SEND_MESSAGE`: a `NotifyMessage` at a port the [`Notify`] makes
    /// and owns, taken and replied by [`Notify::take_message`].
    Message = t::NRF_SEND_MESSAGE,
    /// `NRF_SEND_SIGNAL`: a signal of the calling task that the [`Notify`]
    /// allocates and frees.
    Signal = t::NRF_SEND_SIGNAL,
}

/// A request to be told when a file or directory changes, from
/// [`Library::StartNotify`]. It owns the `NotifyRequest`, the name in it,
/// and the message port or signal the handler uses. Dropping it, or the
/// program ending if it is forgotten (see [`crate::exit`]), ends the request
/// (`EndNotify`), replies every message still at the port, and frees all of
/// it. It cannot leave the task that started it.
///
/// The Autodoc calls `EndNotify` safe after a `StartNotify` that failed.
/// Kickstart 3.2 crashes in it when the name led to no handler, so the
/// request is ended only if it was sent to one (`nr_Handler`).
pub struct Notify<'a> {
    dos: core::marker::PhantomData<&'a Library>,
    held: crate::exit::Tracked<HeldNotify>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for Notify<'_> {
    fn drop(&mut self) {}
}

/// A notification request to end and free, listed by [`crate::exit`].
struct HeldNotify {
    dos: Base,
    /// A block from `alloc_vec`: the request, then the name.
    request: core::ptr::NonNull<t::NotifyRequest>,
}

impl Drop for HeldNotify {
    fn drop(&mut self) {
        let exec = crate::exec_base();
        let request = self.request.as_ptr();
        // SAFETY: the request was passed to StartNotify, or is ready for it,
        // and is as that left it, with the filing system it was sent to in
        // `nr_Handler`. EndNotify removes and replies what is queued at the
        // port; whatever is found there afterwards is replied too before the
        // port goes. At exit this may be another task than the one that
        // started the request: the port is deleted from any task, and the
        // signal is freed only in the task it is of, gone with that task
        // otherwise.
        unsafe {
            if !(*request).nr_Handler.is_null() {
                EndNotify(self.dos, request);
            }
            let flags = (*request).nr_Flags;
            if flags & t::NRF_SEND_MESSAGE != 0 {
                let port = (*request).nr_stuff.nr_Msg.nr_Port;
                loop {
                    let message = crate::exec::GetMsg(exec, port);
                    if message.is_null() {
                        break;
                    }
                    crate::exec::ReplyMsg(exec, message);
                }
                crate::exec::delete_port(port);
            } else if flags & t::NRF_SEND_SIGNAL != 0 && crate::exec::FindTask(exec, core::ptr::null()) == (*request).nr_stuff.nr_Signal.nr_Task {
                crate::exec::FreeSignal(exec, (*request).nr_stuff.nr_Signal.nr_SignalNum as t::BYTE);
            }
            free_vec(request.cast());
        }
    }
}

impl Notify<'_> {
    /// The request, for raw vector calls. It must not be changed.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::NotifyRequest> { self.held.request }

    /// The request's message port, for one that sends messages.
    fn port(&self) -> Option<core::ptr::NonNull<t::MsgPort>> {
        // SAFETY: the request is alive, and with NRF_SEND_MESSAGE its `nr_stuff` is `nr_Msg`, set by StartNotify below.
        unsafe { ((*self.held.request.as_ptr()).nr_Flags & t::NRF_SEND_MESSAGE != 0).then(|| (*self.held.request.as_ptr()).nr_stuff.nr_Msg.nr_Port).and_then(core::ptr::NonNull::new) }
    }

    /// The signal that arrives when the object changes, as a mask for
    /// `Wait`: the signal itself, or the signal of the message port.
    pub fn signal_mask(&self) -> t::ULONG {
        // SAFETY: the request and its port are alive; without a port its `nr_stuff` is `nr_Signal`.
        let bit = unsafe { self.port().map_or((*self.held.request.as_ptr()).nr_stuff.nr_Signal.nr_SignalNum, |port| (*port.as_ptr()).mp_SigBit) };
        1u32.checked_shl(bit.into()).unwrap_or(0)
    }

    /// Takes the next `NotifyMessage` off the port and replies it. True if
    /// there was one: the object has changed. Always false for a request
    /// that sends a signal. Call it until it is false each time
    /// [`Notify::signal_mask`] arrives.
    pub fn take_message(&self) -> bool {
        let Some(port) = self.port() else { return false };
        // SAFETY: the port is this value's own; only the handler sends to it, and every message is replied once, here or in `drop`.
        unsafe {
            let message = crate::exec::GetMsg(crate::exec_base(), port.as_ptr());
            if !message.is_null() {
                crate::exec::ReplyMsg(crate::exec_base(), message);
            }
            !message.is_null()
        }
    }
}

/// What [`Library::ExAll`] reports about each entry: an `ED_` value. Each
/// includes those before it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[repr(i32)]
pub enum ExAllType {
    /// `ED_NAME`: the name.
    Name = t::ED_NAME as i32,
    /// `ED_TYPE`: and the type.
    Type = t::ED_TYPE as i32,
    /// `ED_SIZE`: and the size in bytes.
    Size = t::ED_SIZE as i32,
    /// `ED_PROTECTION`: and the protection bits.
    Protection = t::ED_PROTECTION as i32,
    /// `ED_DATE`: and the date.
    Date = t::ED_DATE as i32,
    /// `ED_COMMENT`: and the comment. Every filing system with `ExAll`
    /// goes this far.
    Comment = t::ED_COMMENT as i32,
    /// `ED_OWNER`: and the owner's user and group id. V37, and any filing
    /// system that keeps none, fails with `ERROR_BAD_NUMBER`: scan again
    /// with `Comment`.
    Owner = t::ED_OWNER as i32,
}

/// One scan of a directory with [`Library::ExAll`]: the `ExAllControl` from
/// `AllocDosObject`, the buffer, the tokenized pattern, and a borrow of the
/// directory's lock. Dropping it ends a scan that is not finished and frees
/// all of it, as does the program's end if it is forgotten (see
/// [`crate::exit`]).
pub struct ExAllControl<'a> {
    control: core::ptr::NonNull<t::ExAllControl>,
    held: crate::exit::Tracked<HeldScan>,
    /// True once the scan has ended.
    done: bool,
    dos: core::marker::PhantomData<&'a Library>,
    locked: core::marker::PhantomData<&'a Lock<'a>>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for ExAllControl<'_> {
    fn drop(&mut self) {}
}

/// A directory scan to end and free, listed by [`crate::exit`] as made from
/// the lock it reads, which must not be released before it ends.
struct HeldScan {
    dos: Base,
    lock: t::BPTR,
    /// From `AllocDosObject`, freed here.
    control: *mut t::ExAllControl,
    /// A block from `alloc_vec`: `size` bytes of buffer, then the pattern;
    /// NULL if there was no memory for it.
    buffer: *mut u8,
    size: t::LONG,
    data: ExAllType,
    /// True between an `ExAll` call that returned non-zero and the end.
    more: bool,
}

impl HeldScan {
    /// One more `ExAll` call with the scan's arguments; true if the scan
    /// goes on.
    ///
    /// # Safety
    /// The caller must be a process and the scan not have ended.
    unsafe fn call(&mut self) -> bool {
        let raw = self.control;
        // SAFETY: the lock is on a directory and held, the buffer is longword aligned and `size` bytes, the control block is from AllocDosObject with `eac_LastKey` zero at first and untouched since, its pattern is NULL or tokenized, and lock, buffer, size and type are the same at every call of the scan.
        self.more = unsafe {
            (*raw).eac_Entries = 0;
            ExAll(self.dos, self.lock, self.buffer.cast(), self.size, self.data as t::LONG, raw)
        } != 0;
        self.more
    }
}

impl Drop for HeldScan {
    fn drop(&mut self) {
        // SAFETY: a handle that closes nothing, to read the version.
        let version = unsafe { Library::from_raw(self.dos) }.version();
        if self.more && version >= 47 {
            // SAFETY: these are the arguments of the ExAll call that returned non-zero, and the scan has not ended; the vector exists from V39.
            unsafe { ExAllEnd(self.dos, self.lock, self.buffer.cast(), self.size, self.data as t::LONG, self.control) };
            // The scan has ended: nothing may call ExAll for it again.
            self.more = false;
        }
        // V37 has no ExAllEnd, and that of V39 is not called: on Kickstart 3.0, for a scan of RAM:, it returns with D2 changed to 1035 (ACTION_EXAMINE_ALL_END) and all chip memory gone from the free list. There the scan is run to its end, as the Autodoc requires of V37.
        // SAFETY: a process made the scan, which has not ended; at exit the main task, a process, ends it before its lock is released.
        while self.more && unsafe { self.call() } {}
        // SAFETY: the scan has ended, so nothing uses the buffer, the pattern in it or the control block. FreeVec accepts NULL.
        unsafe {
            free_vec(self.buffer);
            FreeDosObject(self.dos, t::DOS_EXALLCONTROL, self.control.cast());
        }
    }
}

impl<'a> ExAllControl<'a> {
    /// The smallest buffer accepted. The NDK names no minimum; this holds
    /// an entry with the longest name and comment the ROM filing system
    /// keeps.
    pub const MIN_SIZE: usize = 512;

    /// Prepares a scan of the directory `lock` is on, `size` bytes of
    /// entries at a time, each reported up to `data`. With `pattern`, only
    /// names that match it are reported, upper and lower case being the
    /// same; it is tokenized here by `ParsePatternNoCase`. No entry is
    /// read yet.
    ///
    /// Errors: `ERROR_BAD_NUMBER` for a `size` below
    /// [`ExAllControl::MIN_SIZE`] or above 2 GB; `ERROR_OBJECT_WRONG_TYPE`
    /// for a lock that is not on a directory (the lock is examined first,
    /// which the V39 directory cache filing system also needs);
    /// `ERROR_ACTION_NOT_KNOWN` with `dos.library` V40 to V46, whose ROM
    /// filing system can crash the machine from `ExAll` when the disk has
    /// an error unless a SetPatch that cannot be asked for has run: read
    /// the directory with [`Library::Examine`] and [`Library::ExNext`]
    /// there; `ERROR_NO_FREE_STORE`; and what `ParsePatternNoCase` fails
    /// with.
    pub fn new(dos: &'a Library, lock: &'a Lock<'_>, size: usize, data: ExAllType, pattern: Option<&core::ffi::CStr>) -> Result<Self, Error> {
        dos.process()?;
        if !(Self::MIN_SIZE..=i32::MAX as usize - 3).contains(&size) {
            return Err(error(t::ERROR_BAD_NUMBER));
        }
        if (40..47).contains(&dos.version()) {
            return Err(error(t::ERROR_ACTION_NOT_KNOWN));
        }
        if dos.Examine(lock)?.fib_DirEntryType <= 0 {
            return Err(error(t::ERROR_OBJECT_WRONG_TYPE));
        }
        let size = (size + 3) & !3;
        let room = pattern.map_or(0, |pattern| pattern.to_bytes().len() * 2 + 2);
        let control = core::ptr::NonNull::new(dos.alloc_object(DosObjectType::ExAllControl)).ok_or(error(t::ERROR_NO_FREE_STORE))?.cast::<t::ExAllControl>();
        let state = HeldScan { dos: dos.as_raw(), lock: lock.lock, control: control.as_ptr(), buffer: alloc_vec(size + room), size: size as t::LONG, data, more: false };
        // Dropping an owned lock first ends a scan of it that was forgotten.
        let parent = lock.held.as_ref().map_or(dos.parent(), |held| held.parent());
        // SAFETY: the value borrows the lock and `dos`; an unlisted state frees the control block and the buffer when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, parent) }.map_err(|_| error(t::ERROR_NO_FREE_STORE))?;
        let scan = Self { control, held, done: false, dos: core::marker::PhantomData, locked: core::marker::PhantomData };
        if scan.held.buffer.is_null() {
            return Err(error(t::ERROR_NO_FREE_STORE));
        }
        let raw = control.as_ptr();
        // SAFETY: AllocDosObject made the control block, which nothing else uses yet.
        unsafe {
            (*raw).eac_LastKey = 0;
            (*raw).eac_MatchString = core::ptr::null_mut();
            (*raw).eac_MatchFunc = core::ptr::null_mut();
        }
        if let Some(pattern) = pattern {
            // SAFETY: the pattern is NUL-terminated, `room` bytes after the buffer are writable, and the caller is a process.
            let tokens = unsafe { scan.held.buffer.add(size) };
            if unsafe { ParsePatternNoCase(dos.as_raw(), pattern.as_ptr().cast(), tokens, room as t::LONG) } < 0 {
                return Err(dos.failure());
            }
            // SAFETY: as above; the tokens live as long as the control block.
            unsafe { (*raw).eac_MatchString = tokens };
        }
        Ok(scan)
    }

    /// The `ExAllControl`, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::ExAllControl> { self.control }

    /// One more `ExAll` call with the scan's arguments; true if the scan
    /// goes on.
    ///
    /// # Safety
    /// The caller must be a process and the scan not have ended.
    unsafe fn call(&mut self) -> bool {
        // SAFETY: as the caller promises.
        self.done = !unsafe { self.held.call() };
        !self.done
    }
}

/// The entries one [`Library::ExAll`] call put in the buffer. They are
/// replaced by the next call, which cannot be made while this is used.
pub struct ExAllEntries<'c> {
    next: *const t::ExAllData,
    left: t::ULONG,
    start: usize,
    end: usize,
    data: ExAllType,
    buffer: core::marker::PhantomData<&'c [u8]>,
}

impl<'c> Iterator for ExAllEntries<'c> {
    type Item = ExAllEntry<'c>;

    fn next(&mut self) -> Option<ExAllEntry<'c>> {
        /// The bytes of an `ExAllData` that each `ED_` value fills.
        const FILLED: [usize; 7] = [8, 12, 16, 20, 32, 36, 40];
        let address = self.next as usize;
        let inside = address >= self.start && address % 2 == 0 && address.checked_add(FILLED[self.data as usize - 1]).is_some_and(|end| end <= self.end);
        if self.left == 0 || !inside {
            self.left = 0;
            return None;
        }
        self.left -= 1;
        let entry = ExAllEntry { entry: self.next, start: self.start, end: self.end, data: self.data, buffer: core::marker::PhantomData };
        // SAFETY: the entry lies in the buffer ExAll filled, word aligned, and every entry has `ed_Next`.
        self.next = unsafe { (*self.next).ed_Next };
        Some(entry)
    }
}

/// One entry of a directory, as [`Library::ExAll`] reported it. What the
/// scan's [`ExAllType`] does not include is `None`.
#[derive(Clone, Copy)]
pub struct ExAllEntry<'c> {
    entry: *const t::ExAllData,
    start: usize,
    end: usize,
    data: ExAllType,
    buffer: core::marker::PhantomData<&'c [u8]>,
}

impl<'c> ExAllEntry<'c> {
    /// The `ExAllData`, for raw reads. Only the fields the scan's
    /// [`ExAllType`] includes exist.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::ExAllData> {
        // SAFETY: the iterator checked that the entry lies in the buffer.
        unsafe { core::ptr::NonNull::new_unchecked(self.entry.cast_mut()) }
    }

    /// A string of the entry: empty unless it lies in the buffer.
    fn text(&self, text: *const u8) -> &'c core::ffi::CStr {
        let address = text as usize;
        if address < self.start || address >= self.end {
            return c"";
        }
        // SAFETY: these bytes are in the buffer, which was cleared when allocated and is not written while `'c` lasts.
        let bytes = unsafe { core::slice::from_raw_parts(text, self.end - address) };
        core::ffi::CStr::from_bytes_until_nul(bytes).unwrap_or(c"")
    }

    /// The name (`ed_Name`).
    pub fn name(&self) -> &'c core::ffi::CStr {
        // SAFETY: the entry lies in the buffer and every entry has `ed_Name`.
        self.text(unsafe { (*self.entry).ed_Name })
    }

    /// The type (`ed_Type`), as `fib_DirEntryType`: positive for a
    /// directory, negative for a file, `ST_SOFTLINK` for a soft link.
    pub fn entry_type(&self) -> Option<t::LONG> {
        // SAFETY: the entry lies in the buffer and is filled this far.
        (self.data >= ExAllType::Type).then(|| unsafe { (*self.entry).ed_Type })
    }

    /// The size in bytes (`ed_Size`).
    pub fn size(&self) -> Option<t::ULONG> {
        // SAFETY: the entry lies in the buffer and is filled this far.
        (self.data >= ExAllType::Size).then(|| unsafe { (*self.entry).ed_Size })
    }

    /// The protection bits (`ed_Prot`).
    pub fn protection(&self) -> Option<t::ULONG> {
        // SAFETY: the entry lies in the buffer and is filled this far.
        (self.data >= ExAllType::Protection).then(|| unsafe { (*self.entry).ed_Prot })
    }

    /// When it was last changed (`ed_Days`, `ed_Mins`, `ed_Ticks`).
    pub fn date(&self) -> Option<t::DateStamp> {
        // SAFETY: the entry lies in the buffer and is filled this far.
        (self.data >= ExAllType::Date).then(|| unsafe { t::DateStamp { ds_Days: (*self.entry).ed_Days as t::LONG, ds_Minute: (*self.entry).ed_Mins as t::LONG, ds_Tick: (*self.entry).ed_Ticks as t::LONG } })
    }

    /// The comment (`ed_Comment`); empty when there is none.
    pub fn comment(&self) -> Option<&'c core::ffi::CStr> {
        // SAFETY: the entry lies in the buffer and is filled this far.
        (self.data >= ExAllType::Comment).then(|| self.text(unsafe { (*self.entry).ed_Comment }))
    }

    /// The owner's user id (`ed_OwnerUID`).
    pub fn owner_uid(&self) -> Option<t::UWORD> {
        // SAFETY: the entry lies in the buffer and is filled this far.
        (self.data >= ExAllType::Owner).then(|| unsafe { (*self.entry).ed_OwnerUID })
    }

    /// The owner's group id (`ed_OwnerGID`).
    pub fn owner_gid(&self) -> Option<t::UWORD> {
        // SAFETY: the entry lies in the buffer and is filled this far.
        (self.data >= ExAllType::Owner).then(|| unsafe { (*self.entry).ed_OwnerGID })
    }
}

/// The `AnchorPath` flags a program may give to [`Library::MatchFirst`].
const APF_GIVEN: u32 = t::APF_DOWILD | t::APF_DODOT | t::APF_FollowHLinks;

/// The `AnchorPath` flags a program may change between matches.
const APF_CHANGED: u32 = t::APF_DODIR | t::APF_DIDDIR;

/// A search by [`Library::MatchFirst`]: the `AnchorPath`, longword aligned,
/// with its buffer for the full path. `MatchEnd` is called, releasing the
/// locks the search holds, when it is dropped, or when the program ends if
/// it is forgotten (see [`crate::exit`]).
pub struct AnchorPath<'a> {
    dos: core::marker::PhantomData<&'a Library>,
    /// True while the last call found a match, so that `MatchNext` may follow.
    matched: bool,
    held: crate::exit::Tracked<HeldAnchor>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for AnchorPath<'_> {
    fn drop(&mut self) {}
}

/// A search to end and free, listed by [`crate::exit`].
struct HeldAnchor {
    dos: Base,
    /// A block from `alloc_vec`: the `AnchorPath`, then its buffer.
    anchor: core::ptr::NonNull<t::AnchorPath>,
}

impl Drop for HeldAnchor {
    fn drop(&mut self) {
        // SAFETY: MatchFirst was called with this AnchorPath, at this
        // address, and MatchEnd not yet. A process calls it: the one that
        // searched, or at exit the main task, as MatchEnd only releases
        // locks and frees memory. Nothing uses the block afterwards.
        unsafe {
            MatchEnd(self.dos, self.anchor.as_ptr());
            free_vec(self.anchor.as_ptr().cast());
        }
    }
}

impl AnchorPath<'_> {
    /// The `AnchorPath`, for raw reads: `ap_Current->an_Lock` is a lock on
    /// the directory of the match, DOS's own, until the next `MatchNext`.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::AnchorPath> { self.held.anchor }

    /// What `Examine` says of the match (`ap_Info`).
    pub fn info(&self) -> &t::FileInfoBlock {
        // SAFETY: the block is alive and only `MatchNext`, which borrows this value exclusively, writes to it.
        unsafe { &(*self.held.anchor.as_ptr()).ap_Info }
    }

    /// The full path of the match (`ap_Buf`); empty when
    /// [`Library::MatchFirst`] was given no room for it.
    pub fn path(&self) -> &core::ffi::CStr {
        // SAFETY: `ap_Strlen` bytes from `ap_Buf` on are in the block, which was cleared when allocated.
        let bytes = unsafe { core::slice::from_raw_parts((&raw const (*self.held.anchor.as_ptr()).ap_Buf).cast::<u8>(), (*self.held.anchor.as_ptr()).ap_Strlen as usize) };
        core::ffi::CStr::from_bytes_until_nul(bytes).unwrap_or(c"")
    }

    /// The `APF_` flags (`ap_Flags`): `APF_ITSWILD` when the pattern has
    /// wildcards, `APF_DIDDIR` when the match is a directory the search
    /// has just left, `APF_DirChanged`, `APF_NOMEMERR`.
    pub fn flags(&self) -> u8 {
        // SAFETY: the block is alive.
        unsafe { (*self.held.anchor.as_ptr()).ap_Flags as u8 }
    }

    /// Sets `APF_DODIR`, to enter the directory just matched at the next
    /// [`Library::MatchNext`], and `APF_DIDDIR` as in `flags`; a program
    /// clears `APF_DIDDIR` after it has seen it. Other flags stay as they
    /// are, and `APF_DODIR` is left clear unless the match is a directory
    /// and not a soft link. In V37, after a pattern that is one
    /// directory's name, do not change the current directory between
    /// setting `APF_DODIR` and the next `MatchNext`: the name is locked
    /// again, relative to it.
    pub fn set_flags(&mut self, flags: u8) {
        let kind = self.info().fib_DirEntryType;
        let enter = self.matched && kind > 0 && kind != t::ST_SOFTLINK as t::LONG;
        let changed = u32::from(flags) & if enter { APF_CHANGED } else { t::APF_DIDDIR };
        // SAFETY: the block is alive, and these two flags are the program's to change between calls.
        unsafe { (*self.held.anchor.as_ptr()).ap_Flags = ((u32::from(self.flags()) & !APF_CHANGED) | changed) as t::BYTE };
    }

    /// The break signals that ended the search with `ERROR_BREAK`
    /// (`ap_FoundBreak`).
    pub fn found_break(&self) -> t::ULONG {
        // SAFETY: the block is alive.
        unsafe { (*self.held.anchor.as_ptr()).ap_FoundBreak as t::ULONG }
    }
}

impl Library {
    /// The kinds of entry in `flags`, if they are kinds `list` has locked
    /// and `flags` has nothing but kinds and `LDF_READ` or `LDF_WRITE`.
    fn list_kinds(&self, list: &DosListLock<'_>, flags: t::ULONG) -> Option<t::ULONG> {
        let kinds = flags & LDF_KINDS;
        (kinds != 0 && kinds & !list.flags() == 0 && flags & !(LDF_KINDS | LDF_ACCESS) == 0).then_some(kinds)
    }

    /// Locks the DOS list (`LockDosList`), waiting until it is free.
    /// `flags` are `LDF_READ` or `LDF_WRITE` and one or more of
    /// `LDF_DEVICES`, `LDF_VOLUMES` and `LDF_ASSIGNS`; anything else is
    /// `None`, as is a 127th lock inside others (each also forbids task
    /// switching). The list is unlocked when the result is dropped. Read
    /// [`DosListLock`] for what must not be called meanwhile; a handler
    /// must not ask for `LDF_WRITE` here but use
    /// [`Library::AttemptLockDosList`].
    ///
    /// ```no_run
    /// use amiga_sys::types::{LDF_READ, LDF_VOLUMES};
    /// let dos = amiga_sys::Dos::open(37)?;
    /// let mut names = [[0u8; 32]; 8];
    /// let mut lengths = [0; 8];
    /// let list = dos.LockDosList(LDF_VOLUMES | LDF_READ).ok_or("bad flags")?;
    /// let mut entry = None;
    /// let mut count = 0;
    /// while let Some(next) = dos.NextDosEntry(&list, entry, LDF_VOLUMES) {
    ///     if count < names.len() && next.task().is_some() {
    ///         lengths[count] = next.name(&mut names[count]).len();
    ///         count += 1;
    ///     }
    ///     entry = Some(next);
    /// }
    /// dos.UnLockDosList(list);
    /// // Only now may the volumes be locked or asked for their size.
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn LockDosList(&self, flags: t::ULONG) -> Option<DosListLock<'_>> {
        self.lock_list(flags, |flags| {
            // SAFETY: the flags are an access and kinds, and the result's drop is the one UnLockDosList with them.
            unsafe { LockDosList(self.as_raw(), flags) }
        })
    }

    /// Locks the DOS list if it is free (`AttemptLockDosList`), and is
    /// `None` at once if it is not; otherwise as [`Library::LockDosList`].
    /// Before 39.24 the vector's result for a busy list can be 1, which is
    /// `None` here too.
    pub fn AttemptLockDosList(&self, flags: t::ULONG) -> Option<DosListLock<'_>> {
        self.lock_list(flags, |flags| {
            // SAFETY: the flags are an access and kinds, and the result's drop is the one UnLockDosList with them.
            unsafe { AttemptLockDosList(self.as_raw(), flags) }
        })
    }

    /// Checks the flags and the forbid count, locks, and wraps a result
    /// that says the list is locked.
    fn lock_list(&self, flags: t::ULONG, lock: impl FnOnce(t::ULONG) -> *mut t::DosList) -> Option<DosListLock<'_>> {
        let access = flags & LDF_ACCESS;
        // SAFETY: ExecBase is valid, and the count read is the calling task's.
        let nested = unsafe { (*crate::exec_base()).TDNestCnt };
        if (access != t::LDF_READ && access != t::LDF_WRITE) || flags & LDF_KINDS == 0 || flags & !(LDF_KINDS | LDF_ACCESS) != 0 || nested >= t::BYTE::MAX - 1 {
            return None;
        }
        let node = crate::exit::Reserved::new()?;
        let head = lock(flags);
        (head as usize > 1).then(|| DosListLock::held(self, flags, core::ptr::NonNull::new(head).unwrap_or(core::ptr::NonNull::dangling()), node))
    }

    /// Unlocks the DOS list (`UnLockDosList`), as dropping the lock does.
    pub fn UnLockDosList(&self, list: DosListLock<'_>) {
        drop(list);
    }

    /// The entry after `dlist` of the kinds in `flags` (`NextDosEntry`), or
    /// the first one for `None`. `None` after the last, and for kinds
    /// `list` has not locked.
    pub fn NextDosEntry<'l>(&self, list: &'l DosListLock<'_>, dlist: Option<DosEntry<'l>>, flags: t::ULONG) -> Option<DosEntry<'l>> {
        let kinds = self.list_kinds(list, flags)?;
        let from = dlist.map_or(list.head, |entry| entry.entry);
        // SAFETY: the list is locked for these kinds for `'l`, and `from` is what locking returned or an entry got from the list since.
        let entry = core::ptr::NonNull::new(unsafe { NextDosEntry(self.as_raw(), from.as_ptr(), kinds) })?;
        Some(DosEntry { entry, list: core::marker::PhantomData })
    }

    /// The next entry after `dlist`, or the first for `None`, with this
    /// name and of the kinds in `flags` (`FindDosEntry`). The name has no
    /// colon, and upper and lower case are the same. `None` if there is
    /// none, for a name with a colon, and for kinds `list` has not locked.
    ///
    /// The vector starts its search with `dlist` itself, and finds an
    /// entry of that name again and again; the loop in the Autodoc of
    /// `LockDosList` never ends. This method goes on to the entry after
    /// one the vector hands back.
    pub fn FindDosEntry<'l>(&self, list: &'l DosListLock<'_>, dlist: Option<DosEntry<'l>>, name: &core::ffi::CStr, flags: t::ULONG) -> Option<DosEntry<'l>> {
        let kinds = self.list_kinds(list, flags)?;
        if name.to_bytes().contains(&b':') {
            return None;
        }
        // SAFETY: the list is locked for these kinds for `'l`, `from` is what locking returned or an entry got from the list since, and the name is NUL-terminated.
        let find = |from: core::ptr::NonNull<t::DosList>| core::ptr::NonNull::new(unsafe { FindDosEntry(self.as_raw(), from.as_ptr(), name.as_ptr().cast(), kinds) });
        let mut entry = find(dlist.map_or(list.head, |entry| entry.entry))?;
        if dlist.is_some_and(|from| from.entry == entry) {
            entry = find(self.NextDosEntry(list, dlist, kinds)?.entry)?;
        }
        Some(DosEntry { entry, list: core::marker::PhantomData })
    }

    /// Checks what every assign call needs: a process, a name of 1 to 30
    /// bytes without a colon, and that the program holds no
    /// [`DosListLock`] (`ERROR_OBJECT_IN_USE`). The NDK gives no longest
    /// name; Kickstart 3.2 refuses 31 bytes itself, and loses 16 bytes of
    /// memory each time it does.
    fn assign(&self, name: &core::ffi::CStr) -> Result<(), Error> {
        self.process()?;
        let bytes = name.to_bytes();
        if bytes.is_empty() || bytes.len() > 30 || bytes.contains(&b':') {
            return Err(error(t::ERROR_INVALID_COMPONENT_NAME));
        }
        if DOS_LIST_LOCKS.load(core::sync::atomic::Ordering::Relaxed) != 0 {
            return Err(error(t::ERROR_OBJECT_IN_USE));
        }
        Ok(())
    }

    /// Makes `name`, given without a colon, an assign to what `lock` is on
    /// (`AssignLock`), replacing an assign of that name; `None` cancels
    /// the assign. On success the lock is the assign's; on failure it is
    /// handed back with the error. The old assign's locks are released:
    /// a program still working through them loses its footing, as when
    /// the user cancels an assign.
    ///
    /// Refused without calling: a name that is empty, longer than 30
    /// bytes or has a colon (`ERROR_INVALID_COMPONENT_NAME`), and any
    /// assign call while the program holds a [`DosListLock`]
    /// (`ERROR_OBJECT_IN_USE`).
    ///
    /// ```no_run
    /// use amiga_sys::dos::Access;
    /// let dos = amiga_sys::Dos::open(37)?;
    /// let work = dos.Lock(c"RAM:", Access::Read)?;
    /// dos.AssignLock(c"WORK", Some(work)).map_err(|(error, _lock)| error)?;
    /// dos.AssignLock(c"WORK", None).map_err(|(error, _)| error)?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AssignLock<'k>(&self, name: &core::ffi::CStr, lock: Option<Lock<'k>>) -> Result<(), (Error, Option<Lock<'k>>)> {
        if let Err(failure) = self.assign(name) {
            return Err((failure, lock));
        }
        // SAFETY: the name is NUL-terminated without a colon, the lock is zero or one this value owns, and the caller is a process.
        if unsafe { AssignLock(self.as_raw(), name.as_ptr().cast(), lock.as_ref().map_or(t::BPTR::NULL, |lock| lock.lock)) } == 0 {
            return Err((self.failure(), lock));
        }
        // The assign owns the lock now.
        // SAFETY: the assign releases it.
        lock.map(|lock| unsafe { lock.into_raw() });
        Ok(())
    }

    /// Makes `name` an assign to a path that is locked when the assign is
    /// first used (`AssignLate`). Refusals as for [`Library::AssignLock`].
    /// The NDK does not say whether an assign of that name is replaced.
    pub fn AssignLate(&self, name: &core::ffi::CStr, path: &core::ffi::CStr) -> Result<(), Error> {
        self.assign(name)?;
        // SAFETY: both strings are NUL-terminated, the name without a colon, and the caller is a process.
        self.done(unsafe { AssignLate(self.as_raw(), name.as_ptr().cast(), path.as_ptr().cast()) } != 0)
    }

    /// Makes `name` an assign to a path that is looked up each time the
    /// assign is used (`AssignPath`). Refusals as for
    /// [`Library::AssignLock`]. The NDK does not say whether an assign of
    /// that name is replaced.
    pub fn AssignPath(&self, name: &core::ffi::CStr, path: &core::ffi::CStr) -> Result<(), Error> {
        self.assign(name)?;
        // SAFETY: both strings are NUL-terminated, the name without a colon, and the caller is a process.
        self.done(unsafe { AssignPath(self.as_raw(), name.as_ptr().cast(), path.as_ptr().cast()) } != 0)
    }

    /// Adds a directory to an assign (`AssignAdd`), which must have been
    /// made by `AssignLock` or be a late assign already used. On success
    /// the lock is the assign's; on failure it is handed back with the
    /// error. Refusals as for [`Library::AssignLock`].
    pub fn AssignAdd<'k>(&self, name: &core::ffi::CStr, lock: Lock<'k>) -> Result<(), (Error, Lock<'k>)> {
        if let Err(failure) = self.assign(name) {
            return Err((failure, lock));
        }
        // SAFETY: the name is NUL-terminated without a colon, this value owns the lock, and the caller is a process.
        if unsafe { AssignAdd(self.as_raw(), name.as_ptr().cast(), lock.lock) } == 0 {
            return Err((self.failure(), lock));
        }
        // SAFETY: the assign owns the lock now.
        unsafe { lock.into_raw() };
        Ok(())
    }

    /// Takes the directory `lock` is on out of an assign
    /// (`RemAssignList`); the lock stays the caller's. Before 39.24 the
    /// first directory of an assign is never removed. Refusals as for
    /// [`Library::AssignLock`].
    pub fn RemAssignList(&self, name: &core::ffi::CStr, lock: &Lock<'_>) -> Result<(), Error> {
        self.assign(name)?;
        // SAFETY: the name is NUL-terminated without a colon, the lock is held, and the caller is a process.
        self.done(unsafe { RemAssignList(self.as_raw(), name.as_ptr().cast(), lock.lock) } != 0)
    }

    /// Asks to be told when the file or directory `name` changes
    /// (`StartNotify`); for a file, when it is closed after a change.
    /// `flags` may have `NRF_NOTIFY_INITIAL`, to be told once at the start
    /// as well, and with [`NotifyBy::Message`] `NRF_WAIT_REPLY`, to be
    /// sent no message while one is not yet replied; anything else is
    /// `ERROR_BAD_NUMBER`. `user_data` goes into `nr_UserData`. The
    /// request is ended when the result is dropped.
    ///
    /// Not every filing system does this: one that does not fails the
    /// call with its error, most often `ERROR_ACTION_NOT_KNOWN`. A name on
    /// a device that is not a filing system (`IsFileSystem`), such as
    /// `CON:` or `NIL:`, or on one whose name is longer than 30 bytes, is
    /// `ERROR_ACTION_NOT_KNOWN` without a request being made: such a
    /// handler may be gone before the request could be ended. Out of
    /// memory, ports or signals is `ERROR_NO_FREE_STORE`.
    ///
    /// ```no_run
    /// use amiga_sys::dos::NotifyBy;
    /// use amiga_sys::types::SIGBREAKF_CTRL_C;
    /// let dos = amiga_sys::Dos::open(37)?;
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let notify = dos.StartNotify(c"RAM:watched", NotifyBy::Signal, 0, 0)?;
    /// while exec.Wait(notify.signal_mask() | SIGBREAKF_CTRL_C) & SIGBREAKF_CTRL_C == 0 {
    ///     dos.PutStr(c"changed\n")?;
    /// }
    /// dos.EndNotify(notify);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn StartNotify(&self, name: &core::ffi::CStr, by: NotifyBy, flags: t::ULONG, user_data: t::ULONG) -> Result<Notify<'_>, Error> {
        self.process()?;
        let allowed = t::NRF_NOTIFY_INITIAL | if by == NotifyBy::Message { t::NRF_WAIT_REPLY } else { 0 };
        if flags & !allowed != 0 {
            return Err(error(t::ERROR_BAD_NUMBER));
        }
        // A path with no device, or one that starts with a colon, is on the filing system of the current directory.
        let mut device = [0u8; 32];
        if let Some(colon) = name.to_bytes().iter().position(|&byte| byte == b':').filter(|&colon| colon > 0) {
            let Some(room) = device.get_mut(..=colon).filter(|room| room.len() < 32) else { return Err(error(t::ERROR_ACTION_NOT_KNOWN)) };
            room.copy_from_slice(&name.to_bytes()[..=colon]);
            // SAFETY: `device` is a NUL-terminated device name with its colon, and the caller is a process.
            if unsafe { IsFileSystem(self.as_raw(), device.as_ptr()) } == 0 {
                return Err(error(t::ERROR_ACTION_NOT_KNOWN));
            }
        }
        let exec = crate::exec_base();
        let bytes = name.to_bytes_with_nul();
        let node = crate::exit::Reserved::new().ok_or(error(t::ERROR_NO_FREE_STORE))?;
        let block = alloc_vec(size_of::<t::NotifyRequest>() + bytes.len()).cast::<t::NotifyRequest>();
        let request = core::ptr::NonNull::new(block).ok_or(error(t::ERROR_NO_FREE_STORE))?;
        // SAFETY: the block holds a cleared NotifyRequest and room for the name after it; a port or signal made here is the calling task's.
        let ready = unsafe {
            let text = block.add(1).cast::<u8>();
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), text, bytes.len());
            (*block).nr_Name = text;
            (*block).nr_UserData = user_data;
            match by {
                NotifyBy::Message => {
                    let port = crate::exec::CreateMsgPort(exec);
                    (*block).nr_stuff.nr_Msg.nr_Port = port;
                    !port.is_null()
                }
                NotifyBy::Signal => {
                    let signal = crate::exec::AllocSignal(exec, -1);
                    (*block).nr_stuff.nr_Signal.nr_Task = crate::exec::FindTask(exec, core::ptr::null());
                    (*block).nr_stuff.nr_Signal.nr_SignalNum = signal as t::UBYTE;
                    signal >= 0
                }
            }
        };
        if !ready {
            // SAFETY: nothing else has the block.
            unsafe { free_vec(block.cast()) };
            return Err(error(t::ERROR_NO_FREE_STORE));
        }
        // SAFETY: as above; the flags are set last, so that only a request with its port or signal says it has one.
        unsafe { (*block).nr_Flags = by as t::ULONG | flags };
        // SAFETY: the value borrows `self`, so it cannot outlive the handle's open.
        let held = unsafe { node.list(HeldNotify { dos: self.as_raw(), request }, self.parent()) };
        let notify = Notify { dos: core::marker::PhantomData, held };
        // SAFETY: the caller is a process; the request has a NUL-terminated name, one of the two flags with its port or its task and signal, and zeroes elsewhere; it, the name and the port or signal stay as they are until EndNotify in `drop`.
        if unsafe { StartNotify(self.as_raw(), block) } == 0 {
            let failure = self.failure();
            // Its drop ends the request if a filing system was given it, and frees it.
            drop(notify);
            return Err(failure);
        }
        Ok(notify)
    }

    /// Ends a notification request (`EndNotify`), as dropping it does.
    pub fn EndNotify(&self, notify: Notify<'_>) {
        drop(notify);
    }

    /// Reads the next entries of a directory into the scan's buffer
    /// (`ExAll`): one call of the Autodoc's loop. `Ok(Some(entries))` for
    /// each call made, the last one included, with none, some or many
    /// entries; `Ok(None)`, without calling, once the scan has ended. An
    /// error ends the scan. A filing system without `ExAll` is read by
    /// DOS with `Examine` and `ExNext`, with the same result.
    ///
    /// ```no_run
    /// use amiga_sys::dos::{Access, ExAllControl, ExAllType};
    /// let dos = amiga_sys::Dos::open(37)?;
    /// let directory = dos.Lock(c"RAM:", Access::Read)?;
    /// let mut control = ExAllControl::new(&dos, &directory, 2048, ExAllType::Size, Some(c"#?.info"))?;
    /// let mut bytes = 0;
    /// while let Some(entries) = dos.ExAll(&mut control)? {
    ///     for entry in entries {
    ///         bytes += entry.size().unwrap_or(0);
    ///     }
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn ExAll<'c>(&self, control: &'c mut ExAllControl<'_>) -> Result<Option<ExAllEntries<'c>>, Error> {
        self.process()?;
        if control.done {
            return Ok(None);
        }
        // SAFETY: the caller is a process and the scan has not ended.
        if !unsafe { control.call() } {
            let failure = self.failure();
            if failure != error(t::ERROR_NO_MORE_ENTRIES) {
                return Err(failure);
            }
        }
        let scan = &control.held;
        let start = scan.buffer as usize;
        // SAFETY: the control block is alive, and ExAll set its count of entries.
        let left = unsafe { (*scan.control).eac_Entries };
        Ok(Some(ExAllEntries { next: scan.buffer.cast(), left, start, end: start + scan.size as usize, data: scan.data, buffer: core::marker::PhantomData }))
    }

    /// Finds the first file or directory that matches a pattern
    /// (`MatchFirst`). `strlen` is the room for the full path of each
    /// match, [`AnchorPath::path`]; with zero only the name, in
    /// [`AnchorPath::info`], is given. `flags` may have `APF_DOWILD`,
    /// `APF_DODOT` and `APF_FollowHLinks`, and `break_bits` the
    /// `SIGBREAKF_CTRL_C` to `SIGBREAKF_CTRL_F` signals that end the
    /// search with `ERROR_BREAK`; anything else, or a `strlen` above
    /// 32767, is `ERROR_BAD_NUMBER`. An error, `ERROR_NO_MORE_ENTRIES`
    /// and `ERROR_OBJECT_NOT_FOUND` for no match included, ends the
    /// search. A name without wildcards that is a soft link which cannot
    /// be resolved is `ERROR_OBJECT_NOT_FOUND`.
    ///
    /// ```no_run
    /// let dos = amiga_sys::Dos::open(37)?;
    /// let mut anchor = dos.MatchFirst(c"RAM:#?.info", 256, 0, 0)?;
    /// loop {
    ///     dos.PutStr(anchor.path())?;
    ///     if !dos.MatchNext(&mut anchor)? {
    ///         break;
    ///     }
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn MatchFirst(&self, pat: &core::ffi::CStr, strlen: usize, flags: u8, break_bits: t::ULONG) -> Result<AnchorPath<'_>, Error> {
        self.process()?;
        const BREAKS: t::ULONG = t::SIGBREAKF_CTRL_C | t::SIGBREAKF_CTRL_D | t::SIGBREAKF_CTRL_E | t::SIGBREAKF_CTRL_F;
        if strlen > i16::MAX as usize || u32::from(flags) & !APF_GIVEN != 0 || break_bits & !BREAKS != 0 {
            return Err(error(t::ERROR_BAD_NUMBER));
        }
        // Taken first: MatchEnd is due from the MatchFirst call on, whatever it returns.
        let node = crate::exit::Reserved::new().ok_or(error(t::ERROR_NO_FREE_STORE))?;
        let block = alloc_vec(size_of::<t::AnchorPath>() + strlen).cast::<t::AnchorPath>();
        let anchor = core::ptr::NonNull::new(block).ok_or(error(t::ERROR_NO_FREE_STORE))?;
        // SAFETY: the block holds a cleared AnchorPath, longword aligned, and `strlen` bytes after it.
        unsafe {
            (*block).ap_BreakBits = break_bits as t::LONG;
            (*block).ap_Flags = flags as t::BYTE;
            (*block).ap_Strlen = strlen as t::WORD;
        }
        // From here dropping the state calls MatchEnd, which every MatchFirst needs whatever it returned.
        // SAFETY: the value borrows `self`, so it cannot outlive the handle's open.
        let held = unsafe { node.list(HeldAnchor { dos: self.as_raw(), anchor }, self.parent()) };
        let mut search = AnchorPath { dos: core::marker::PhantomData, matched: false, held };
        // SAFETY: the pattern is NUL-terminated, the AnchorPath is set up with no search open in it and stays at its address until MatchEnd, and the caller is a process.
        let failure = unsafe { MatchFirst(self.as_raw(), pat.as_ptr().cast(), block) };
        if failure != 0 {
            return Err(Error { code: failure });
        }
        search.matched = true;
        Ok(search)
    }

    /// Finds the next match (`MatchNext`). `Ok(false)` after the last
    /// one, and from then on without calling; an error ends the search
    /// too.
    pub fn MatchNext(&self, anchor: &mut AnchorPath<'_>) -> Result<bool, Error> {
        self.process()?;
        if !anchor.matched {
            return Ok(false);
        }
        // SAFETY: MatchFirst and every MatchNext since returned zero for this AnchorPath, which is at the same address with only the two flags changed, and the caller is a process.
        let failure = unsafe { MatchNext(self.as_raw(), anchor.held.anchor.as_ptr()) };
        anchor.matched = failure == 0;
        if failure == 0 || failure == t::ERROR_NO_MORE_ENTRIES as t::LONG { Ok(anchor.matched) } else { Err(Error { code: failure }) }
    }

    /// Ends a search (`MatchEnd`), as dropping it does.
    pub fn MatchEnd(&self, anchor: AnchorPath<'_>) {
        drop(anchor);
    }
}

impl V39<'_> {
    /// Ends a scan before its last entry (`ExAllEnd`), as dropping it
    /// does. Dropping works with V37 too, which has no `ExAllEnd`: there
    /// the rest of the directory is read and thrown away, as its Autodoc
    /// requires. So it is with V39, whose `ExAllEnd` damages the list of
    /// free memory when the filing system cannot end a scan (seen with
    /// `RAM:` on Kickstart 3.0); the vector is called from V47.
    pub fn ExAllEnd(&self, control: ExAllControl<'_>) {
        drop(control);
    }
}
