//! Libraries, DOS, ports, and device I/O; re-exported at the crate root.

use amiga_sys::exit::{Parent, Reserved, Tracked};
use amiga_sys::{self as sys, dos, exec_base, types as t};
use core::ffi::{CStr, c_void};
use core::fmt;
use core::marker::PhantomData;
use core::ptr::null_mut;

/// AmigaDOS process return code for success.
pub const RETURN_OK: i32 = t::RETURN_OK as i32;
/// AmigaDOS process return code for a warning.
pub const RETURN_WARN: i32 = t::RETURN_WARN as i32;
/// AmigaDOS process return code for an error.
pub const RETURN_ERROR: i32 = t::RETURN_ERROR as i32;
/// AmigaDOS process return code for a fatal failure.
pub const RETURN_FAIL: i32 = t::RETURN_FAIL as i32;

/// An open exec library, closed on drop, or when the program ends if it is
/// forgotten or still open when the program panics or exits.
pub struct Library {
    base: *mut t::Library,
    /// `None` for a base borrowed from the startup code.
    held: Option<Tracked<HeldLibrary>>,
}

/// One `OpenLibrary`, closed once.
struct HeldLibrary(*mut t::Library);

impl Drop for HeldLibrary {
    fn drop(&mut self) {
        // SAFETY: opened in `Library::open` and closed exactly once.
        unsafe { sys::CloseLibrary(exec_base(), self.0) }
    }
}

impl Library {
    /// Opens `name` at `version` or newer; returns `None` when unavailable.
    pub fn open(name: &CStr, version: u32) -> Option<Self> {
        let node = Reserved::<HeldLibrary>::new()?;
        // SAFETY: `name` is NUL-terminated.
        let base = unsafe { sys::OpenLibrary(exec_base(), name.as_ptr().cast(), version) };
        if base.is_null() { return None; }
        // SAFETY: an open library depends on nothing the program frees first.
        Some(Self { base, held: Some(unsafe { node.list(HeldLibrary(base), Parent::NONE) }) })
    }

    /// Returns the borrowed NDK library base pointer.
    ///
    /// Pointer becomes invalid when this guard is dropped.
    pub fn raw(&self) -> *mut t::Library { self.base }

    /// Version and revision of this open library.
    pub fn version_revision(&self) -> (u16, u16) {
        // SAFETY: the library remains open for this handle's lifetime.
        unsafe { ((*self.base).lib_Version, (*self.base).lib_Revision) }
    }

    /// Whether this open library contains a complete six-byte vector at `lvo`.
    pub fn has_vector(&self, lvo: i32) -> bool {
        let Some(distance) = lvo.checked_neg() else { return false; };
        if distance < 6 || distance > i16::MAX as i32 || distance % 6 != 0 {
            return false;
        }
        // SAFETY: the library remains open for this handle's lifetime.
        distance <= unsafe { (*self.base).lib_NegSize } as i32
    }

    /// What is made from this library is given back before it is closed.
    pub(crate) fn parent(&self) -> Parent<'_> {
        self.held.as_ref().map_or(Parent::NONE, Tracked::parent)
    }
}

/// True if exec knows `p` as RAM. Use before trusting a pointer from a DOS list.
pub fn is_ram<T>(p: *const T) -> bool {
    // SAFETY: TypeOfMem only compares the address against the memory lists.
    !p.is_null() && unsafe { sys::TypeOfMem(exec_base(), p.cast()) } != 0
}

/// Converts a BCPL pointer to a machine pointer.
pub fn baddr<T>(b: u32) -> *mut T {
    (b << 2) as usize as *mut T
}

/// dos.library, open for this value's lifetime.
pub struct Dos(Library);

/// Failure while reading a secret from an Amiga console.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretInputError {
    /// Input is redirected or no console is attached.
    NonInteractive,
    /// Console could not enter raw input mode.
    ConsoleMode,
    /// Input ended or user pressed Ctrl-C or Escape.
    Cancelled,
    /// Input exceeded the supplied buffer length.
    TooLong,
}

struct RawConsole<'a> {
    dos: &'a Dos,
    input: t::BPTR,
}

impl Drop for RawConsole<'_> {
    fn drop(&mut self) {
        // SAFETY: this process enabled raw mode on its own input handle.
        unsafe { sys::SetMode(self.dos.base(), self.input, 0) };
    }
}

unsafe extern "C" {
    static __amiga_dos_base: u32;
    static __amiga_wb_message: u32;
}

/// Returns whether Workbench started this program rather than a Shell.
pub fn started_from_workbench() -> bool {
    // SAFETY: the startup code sets this once, before any Rust code runs.
    unsafe { __amiga_wb_message != 0 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Failure while inhibiting, formatting, or resuming a DOS volume.
pub enum FormatError {
    /// Device or volume name failed validation.
    InvalidName,
    /// DOS handler could not be inhibited.
    Inhibit,
    /// Filesystem rejected the format operation.
    Format,
    /// DOS handler could not be resumed after formatting.
    Uninhibit,
}

/// Resumes a DOS handler on drop unless left inhibited for a reboot. A
/// guard that is forgotten, or held when the program panics or exits,
/// resumes the handler when the program ends.
pub struct InhibitGuard<'a> {
    _dos: PhantomData<&'a Dos>,
    held: Tracked<HeldInhibit>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for InhibitGuard<'_> {
    fn drop(&mut self) {}
}

/// The longest DOS name with its colon and NUL: a BCPL string's 255 bytes.
const DEVICE_NAME: usize = 257;

/// An inhibited handler, resumed once unless left inhibited.
struct HeldInhibit {
    dos: dos::Base,
    /// The device name with its NUL, copied: the caller's may not outlive
    /// a forgotten guard.
    device: [u8; DEVICE_NAME],
    resume: bool,
}

impl HeldInhibit {
    /// Resumes the handler once; false when it did not resume.
    fn resume(&mut self) -> bool {
        // SAFETY: the name is NUL-terminated; any process may resume a handler.
        core::mem::take(&mut self.resume)
            && unsafe { sys::Inhibit(self.dos, self.device.as_ptr().cast(), 0) } != 0
    }
}

impl Drop for HeldInhibit {
    fn drop(&mut self) {
        self.resume();
    }
}

impl InhibitGuard<'_> {
    /// Keeps the handler stopped after the guard is dropped.
    pub fn leave_inhibited(mut self) { self.held.resume = false; }

    /// Resumes the handler now; false when it did not resume.
    pub fn resume(mut self) -> bool { self.held.resume() }
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::InvalidName => "invalid device or volume name",
            Self::Inhibit => "could not inhibit filesystem",
            Self::Format => "filesystem rejected format",
            Self::Uninhibit => "filesystem did not resume",
        };
        f.write_str(text)
    }
}

impl Dos {
    /// Borrows dos.library already opened by the Amiga process startup code.
    pub fn startup() -> Option<Self> {
        let base = unsafe { core::ptr::addr_of!(__amiga_dos_base).read_volatile() };
        (base != 0).then_some(Self(Library { base: base as *mut t::Library, held: None }))
    }

    /// Opens `dos.library` at `version` or newer.
    pub fn open(version: u32) -> Option<Self> {
        Library::open(c"dos.library", version).map(Self)
    }

    /// Returns the borrowed DOS library base for raw NDK calls.
    pub fn raw(&self) -> dos::Base { self.base() }

    /// Current task's AmigaDOS error code; calls that do not set it leave the previous value.
    pub fn io_error(&self) -> i32 {
        // SAFETY: DOS base remains open and IoErr reads this task's error state.
        unsafe { sys::IoErr(self.base()) }
    }

    /// Runs an operation without opening AmigaDOS volume requesters for this process.
    /// The previous requester setting is restored when the closure returns.
    pub fn without_requesters<R>(&self, run: impl FnOnce() -> R) -> R {
        sys::dos::without_requesters(run)
    }

    /// Wait for positive `ticks` AmigaDOS timer ticks (50 per second on PAL
    /// systems). Zero or negative values return immediately. Check Ctrl-C
    /// before and after when implementing a cancellable loop.
    pub fn delay(&self, ticks: i32) {
        if ticks <= 0 { return; }
        // SAFETY: this DOS base remains open for the call.
        unsafe { sys::Delay(self.base(), ticks) };
    }

    /// AmigaDOS DateStamp as absolute 50 Hz ticks since the Amiga epoch.
    pub fn ticks_now(&self) -> u64 {
        let mut stamp = t::DateStamp { ds_Days: 0, ds_Minute: 0, ds_Tick: 0 };
        // SAFETY: DOS base remains open and DateStamp writes this local value.
        unsafe { sys::DateStamp(self.base(), &raw mut stamp) };
        u64::from(stamp.ds_Days as u32) * 86_400 * u64::from(t::TICKS_PER_SECOND)
            + u64::from(stamp.ds_Minute as u32) * 60 * u64::from(t::TICKS_PER_SECOND)
            + u64::from(stamp.ds_Tick as u32)
    }

    /// Inhibits a handler until the returned guard drops. `device` must end
    /// in `:`.
    pub fn inhibit(&self, device: &CStr) -> Result<InhibitGuard<'_>, FormatError> {
        let name = device.to_bytes_with_nul();
        if !device.to_bytes().ends_with(b":") || name.len() > DEVICE_NAME {
            return Err(FormatError::InvalidName);
        }
        let node = Reserved::<HeldInhibit>::new().ok_or(FormatError::Inhibit)?;
        let mut held = HeldInhibit { dos: self.base(), device: [0; DEVICE_NAME], resume: false };
        held.device[..name.len()].copy_from_slice(name);
        // SAFETY: the name is NUL-terminated; this process owns the call.
        if unsafe { sys::Inhibit(self.base(), device.as_ptr().cast(), -1) } == 0 {
            return Err(FormatError::Inhibit);
        }
        held.resume = true;
        // SAFETY: the parent is this DOS base, which outlives the guard.
        Ok(InhibitGuard { _dos: PhantomData, held: unsafe { node.list(held, self.0.parent()) } })
    }

    /// Formats an existing DOS mount; always attempts to resume it afterward.
    pub fn format_volume(&self, device: &CStr, volume: &CStr, kind: u32) -> Result<(), FormatError> {
        let path = device.to_bytes();
        let label = volume.to_bytes();
        if !path.ends_with(b":") || path.len() < 2 || label.is_empty() || label.len() > 30
            || label.contains(&b':') || label.contains(&b'/') {
            return Err(FormatError::InvalidName);
        }
        let inhibited = self.inhibit(device)?;
        // SAFETY: both names are NUL-terminated; this process owns the DOS call.
        let formatted = unsafe { sys::Format(self.base(), device.as_ptr().cast(), volume.as_ptr().cast(), kind) } != 0;
        if !inhibited.resume() { Err(FormatError::Uninhibit) }
        else if !formatted { Err(FormatError::Format) }
        else { Ok(()) }
    }

    pub(crate) fn base(&self) -> dos::Base {
        self.0.base as dos::Base
    }

    /// Writes to the process's standard output.
    pub fn print(&self, text: &[u8]) {
        let _ = self.stdout().write_bytes(text);
    }

    /// Reads printable ASCII without echoing it; prints one `*` per byte.
    /// Restores cooked CON mode afterward. The caller must erase `buffer`
    /// after using the secret.
    pub fn read_secret_line(&self, buffer: &mut [u8]) -> Result<usize, SecretInputError> {
        buffer.fill(0);
        // SAFETY: Input returns this process's input handle.
        let input = unsafe { sys::Input(self.base()) };
        // SAFETY: IsInteractive inspects the process-owned input handle.
        if input.0 == 0 || unsafe { sys::IsInteractive(self.base(), input) } == 0 {
            return Err(SecretInputError::NonInteractive);
        }
        // SAFETY: the process owns input; raw mode is restored by RawConsole.
        if unsafe { sys::SetMode(self.base(), input, 1) } == 0 {
            return Err(SecretInputError::ConsoleMode);
        }
        let _raw = RawConsole { dos: self, input };
        let mut used = 0;
        let mut excess = 0usize;
        let result = loop {
            let mut ch = 0u8;
            // SAFETY: ch is writable and the process owns input.
            if unsafe { sys::Read(self.base(), input, (&mut ch as *mut u8).cast(), 1) } != 1
                || ch == 3 || ch == 27 {
                break Err(SecretInputError::Cancelled);
            }
            match ch {
                b'\r' | b'\n' => {
                    break if excess == 0 { Ok(used) } else { Err(SecretInputError::TooLong) };
                }
                8 | 127 if excess > 0 => excess -= 1,
                8 | 127 if used > 0 => {
                    used -= 1;
                    buffer[used] = 0;
                    self.print(b"\x08 \x08");
                }
                32..=126 if excess > 0 || used == buffer.len() => excess += 1,
                32..=126 => {
                    buffer[used] = ch;
                    used += 1;
                    self.print(b"*");
                }
                _ => {}
            }
        };
        self.print(b"\n");
        if result.is_err() {
            for byte in buffer { unsafe { core::ptr::write_volatile(byte, 0) } }
        }
        result
    }

    /// Byte and `core::fmt::Write` output to the process's standard output.
    pub fn stdout(&self) -> DosWriter<'_> {
        // SAFETY: Output returns this process's standard output handle.
        let handle = unsafe { sys::Output(self.base()) };
        DosWriter { dos: self, handle }
    }

    /// Byte and `core::fmt::Write` output to the process's standard error.
    pub fn stderr(&self) -> DosWriter<'_> {
        let handle = if !sys::in_process() {
            t::BPTR::NULL
        } else {
            let version = self.0.version_revision().0;
            // SAFETY: only processes have DOS streams. V47 added ErrorOutput;
            // V36 added pr_CES. A null error stream inherits Output().
            unsafe {
                if version >= 47 {
                    t::BPTR(sys::ErrorOutput(self.base()) as _)
                } else {
                    let process = (*exec_base()).ThisTask.cast::<t::Process>();
                    if version >= 36 && !(*process).pr_CES.is_null() {
                        (*process).pr_CES
                    } else {
                        sys::Output(self.base())
                    }
                }
            }
        };
        DosWriter { dos: self, handle }
    }

    /// The command-line arguments, without the command name.
    pub fn args(&self) -> &[u8] {
        // SAFETY: GetArgStr returns a NUL-terminated string owned by the process.
        unsafe {
            let p = sys::GetArgStr(self.base());
            if p.is_null() {
                return &[];
            }
            CStr::from_ptr(p.cast()).to_bytes()
        }
    }

    /// Opens an existing file for sequential reading.
    ///
    /// Returns `None` when AmigaDOS cannot open `name`.
    pub fn open_read(&self, name: &CStr) -> Option<File<'_>> {
        let node = Reserved::<HeldFile>::new()?;
        // SAFETY: name is NUL-terminated; the handle is closed once by HeldFile.
        let handle =
            unsafe { sys::Open(self.base(), name.as_ptr().cast(), t::MODE_OLDFILE as i32) };
        if handle.is_null() { return None; }
        // SAFETY: the parent is this DOS base, which outlives the file.
        let held = unsafe { node.list(HeldFile { dos: self.base(), handle }, self.0.parent()) };
        Some(File { dos: self, handle, held: Some(held) })
    }

    /// Opens a new file for sequential writing, refusing an existing path.
    /// A partially written file is removed by the caller if writing fails.
    #[cfg(feature = "alloc")]
    pub fn open_write_new(&self, name: &CStr) -> Result<File<'_>, crate::FileError> {
        if self.path_exists(name)? { return Err(crate::FileError::Exists); }
        let node = Reserved::<HeldFile>::new().ok_or(crate::FileError::Open)?;
        // SAFETY: name is NUL-terminated; the registered owner closes the handle.
        let handle = unsafe { sys::Open(self.base(), name.as_ptr().cast(), t::MODE_NEWFILE as i32) };
        if handle.is_null() { return Err(crate::FileError::Open); }
        // SAFETY: the DOS base outlives this returned file.
        let held = unsafe { node.list(HeldFile { dos: self.base(), handle }, self.0.parent()) };
        Ok(File { dos: self, handle, held: Some(held) })
    }

    /// The handler port behind `SYS:`, compared by identity only.
    pub fn boot_port(&self) -> *mut t::MsgPort {
        let base = self.base();
        // SAFETY: the DevProc is read once and released immediately.
        unsafe {
            let dp = sys::GetDeviceProc(base, c"SYS:".as_ptr().cast(), null_mut());
            if dp.is_null() {
                return null_mut();
            }
            let port = (*dp).dvp_Port;
            sys::FreeDeviceProc(base, dp);
            port
        }
    }

    /// Read-locks the DOS device list until the returned value is dropped.
    /// Do not perform device I/O or DOS calls while holding it.
    pub fn lock_devices(&self) -> Option<DeviceList<'_>> {
        let node = Reserved::<HeldDeviceList>::new()?;
        // SAFETY: released once by HeldDeviceList.
        let head = unsafe { sys::LockDosList(self.base(), DEVICE_LIST_READ) };
        if head.is_null() { return None; }
        // SAFETY: the parent is this DOS base, which outlives the lock;
        // ExecBase is valid, and ThisTask is the task that locked.
        let held = unsafe { node.list(HeldDeviceList(self.base(), (*exec_base()).ThisTask), self.0.parent()) };
        Some(DeviceList { dos: self, cur: head, left: 256, _held: held })
    }
}

/// Byte-oriented output handle that also implements [`fmt::Write`].
pub struct DosWriter<'a> {
    dos: &'a Dos,
    handle: t::BPTR,
}

impl DosWriter<'_> {
    /// Writes every byte, retrying short writes.
    ///
    /// Returns [`fmt::Error`] for a missing handle or failed DOS write.
    pub fn write_bytes(&mut self, mut bytes: &[u8]) -> fmt::Result {
        if self.handle.is_null() && !bytes.is_empty() {
            return Err(fmt::Error);
        }
        while !bytes.is_empty() {
            let len = bytes.len().min(i32::MAX as usize);
            // SAFETY: bytes remains valid for len bytes throughout this synchronous call.
            let wrote = unsafe {
                sys::Write(self.dos.base(), self.handle, bytes.as_ptr().cast(), len as i32)
            };
            if wrote <= 0 || wrote as usize > len {
                return Err(fmt::Error);
            }
            bytes = &bytes[wrote as usize..];
        }
        Ok(())
    }
}

impl fmt::Write for DosWriter<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.write_bytes(text.as_bytes())
    }
}

/// Open AmigaDOS file, closed when dropped, or when the program ends if it
/// is forgotten or still open when the program panics or exits.
pub struct File<'a> {
    dos: &'a Dos,
    handle: t::BPTR,
    held: Option<Tracked<HeldFile>>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for File<'_> {
    fn drop(&mut self) {}
}

/// One `Open`, closed once.
struct HeldFile {
    dos: dos::Base,
    handle: t::BPTR,
}

impl Drop for HeldFile {
    fn drop(&mut self) {
        // SAFETY: Open succeeded and this value owns the handle; any
        // process may close it.
        if !self.handle.is_null() { unsafe { sys::Close(self.dos, self.handle) }; }
    }
}

impl File<'_> {
    /// Reads at most `buf.len()` bytes. Zero means EOF for nonempty buffers.
    #[cfg(feature = "alloc")]
    pub fn read_some(&self, buf: &mut [u8]) -> Result<usize, crate::FileError> {
        if buf.is_empty() { return Ok(0); }
        // SAFETY: the buffer and registered handle live through this DOS call.
        let got = unsafe { sys::Read(self.dos.base(), self.handle, buf.as_mut_ptr().cast(),
            buf.len().min(i32::MAX as usize) as i32) };
        if got < 0 || got as usize > buf.len() { Err(crate::FileError::Read) } else { Ok(got as usize) }
    }

    /// Writes every byte, retrying short writes.
    #[cfg(feature = "alloc")]
    pub fn write_all(&self, bytes: &[u8]) -> Result<(), crate::FileError> {
        // SAFETY: the slice is readable for its entire length.
        unsafe { self.write_all_from_raw(bytes.as_ptr(), bytes.len()) }
    }

    /// Write from a readable device mapping without creating a Rust reference.
    ///
    /// # Safety
    /// `bytes` must remain mapped and readable for `len` bytes until return.
    #[cfg(feature = "alloc")]
    pub(crate) unsafe fn write_all_from_raw(
        &self,
        mut bytes: *const u8,
        mut len: usize,
    ) -> Result<(), crate::FileError> {
        while len != 0 {
            let part = len.min(i32::MAX as usize);
            // SAFETY: caller keeps the buffer mapped and this handle is registered.
            let wrote =
                unsafe { sys::Write(self.dos.base(), self.handle, bytes.cast(), part as i32) };
            if wrote <= 0 || wrote as usize > part {
                return Err(crate::FileError::Write);
            }
            bytes = bytes.wrapping_add(wrote as usize);
            len -= wrote as usize;
        }
        Ok(())
    }

    /// Seeks to a byte offset from the beginning of a file.
    #[cfg(feature = "alloc")]
    pub fn seek_abs(&self, offset: u32) -> Result<(), crate::FileError> {
        if offset > i32::MAX as u32 { return Err(crate::FileError::Size); }
        // SAFETY: the registered handle stays open for this DOS call.
        (unsafe { sys::Seek(self.dos.base(), self.handle, offset as i32, t::OFFSET_BEGINNING) } >= 0)
            .then_some(()).ok_or(crate::FileError::Seek)
    }

    /// Closes the file and reports a filesystem close error.
    /// Dropping without `finish` still closes it, but cannot report failure.
    #[cfg(feature = "alloc")]
    pub fn finish(mut self) -> Result<(), crate::FileError> {
        let mut held = self.held.take().expect("open file has an owner").into_inner();
        held.handle = t::BPTR::NULL;
        // SAFETY: this is the only remaining close of the valid handle.
        (unsafe { sys::Close(self.dos.base(), self.handle) } != 0)
            .then_some(()).ok_or(crate::FileError::Write)
    }

    /// Returns file length in bytes and seeks back to the start.
    ///
    /// Returns `None` if either seek fails.
    pub fn len(&self) -> Option<u32> {
        // SAFETY: handle remains open for this value's lifetime.
        unsafe {
            if sys::Seek(self.dos.base(), self.handle, 0, t::OFFSET_END as i32) < 0 {
                return None;
            }
            let len = sys::Seek(self.dos.base(), self.handle, 0, t::OFFSET_BEGINNING);
            (len >= 0).then_some(len as u32)
        }
    }

    /// Fills `buf` from the current position; returns `false` on EOF or I/O error.
    pub fn read_exact(&self, mut buf: &mut [u8]) -> bool {
        while !buf.is_empty() {
            // SAFETY: buf is valid for its length and handle remains open.
            let got = unsafe {
                sys::Read(
                    self.dos.base(),
                    self.handle,
                    buf.as_mut_ptr().cast(),
                    buf.len().min(i32::MAX as usize) as i32,
                )
            };
            if got <= 0 || got as usize > buf.len() {
                return false;
            }
            buf = &mut buf[got as usize..];
        }
        true
    }
}


const DEVICE_LIST_READ: u32 = t::LDF_DEVICES | t::LDF_READ;

/// A locked walk over DOS devices, bounded so a damaged list cannot hang it.
/// The lock is given back on drop, or when the program ends if the walk is
/// forgotten or still held when the program panics or exits.
pub struct DeviceList<'a> {
    dos: &'a Dos,
    cur: *mut t::DosList,
    left: u32,
    _held: Tracked<HeldDeviceList>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for DeviceList<'_> {
    fn drop(&mut self) {}
}

/// One read lock of the device list and the task that took it, given back
/// once.
struct HeldDeviceList(dos::Base, *mut t::Task);

impl Drop for HeldDeviceList {
    fn drop(&mut self) {
        // SAFETY: paired with LockDosList in `lock_devices`, by this task.
        unsafe { dos::unlock_dos_list_of(self.0, DEVICE_LIST_READ, self.1) }
    }
}

impl DeviceList<'_> {
    /// Returns the next DOS device entry while the list remains locked.
    ///
    /// Stops after 256 entries even if a damaged list continues.
    pub fn next(&mut self) -> Option<&t::DosList> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        // SAFETY: `cur` came from this locked list.
        self.cur = unsafe { sys::NextDosEntry(self.dos.base(), self.cur, DEVICE_LIST_READ) };
        // SAFETY: entries stay valid while the list is locked.
        unsafe { self.cur.as_ref() }
    }
}


/// Larger than any standard IORequest: OpenDevice on an arbitrary device writes
/// its own defaults, and an IOExtTD-sized buffer would let it corrupt the heap.
const REQUEST_BYTES: u32 = 256;

/// An opened exec device with its reply port and request, closed on drop,
/// or when the program ends if it is forgotten or still open when the
/// program panics or exits.
pub struct IoDevice {
    request: *mut t::IOStdReq,
    held: Tracked<HeldDevice>,
}

/// A reply port, a request on it, and whether the device is open on it,
/// whether a command is in progress, and whether the disk behind it must be
/// written out and stopped before it is closed; each given back once.
struct HeldDevice {
    port: *mut t::MsgPort,
    request: *mut t::IOStdReq,
    open: bool,
    busy: bool,
    flush: bool,
}

impl HeldDevice {
    /// Takes the request's reply. At the program's end the port may signal
    /// a task that has ended: it is made to signal this one, or polled when
    /// this task has no free signal.
    ///
    /// # Safety
    /// The request is live and was sent, and nothing else waits on its port.
    unsafe fn wait(&self) {
        let exec = exec_base();
        // SAFETY: as the caller promises.
        unsafe {
            if !sys::exec::adopt_port(self.port) {
                while sys::CheckIO(exec, self.request.cast()).is_null() {}
            }
            sys::WaitIO(exec, self.request.cast());
        }
    }

    /// Stops an interrupted request before this owner reuses or closes it.
    unsafe fn abort_pending(&mut self) {
        if self.busy {
            // SAFETY: the request is live and this owner alone waits on its port.
            unsafe {
                sys::AbortIO(exec_base(), self.request.cast());
                self.wait();
            }
            self.busy = false;
        }
    }
}

impl Drop for HeldDevice {
    fn drop(&mut self) {
        let exec = exec_base();
        // SAFETY: each part was made by `IoDevice::open` and is given back
        // once, newest first. A command is in progress only when the task
        // doing it was stopped inside DoIO, at the program's end: it is
        // aborted and its reply taken. The request is idle when the disk's
        // two commands are sent.
        unsafe {
            if !self.request.is_null() {
                self.abort_pending();
                if self.open {
                    if self.flush {
                        // trackdisk.device writes a changed track only when
                        // asked or when another track is wanted, and leaves
                        // its motor to the program to stop (Autodocs:
                        // CMD_UPDATE, TD_MOTOR). Other disks write out their
                        // cache and turn off their light.
                        for command in [t::CMD_UPDATE, t::TD_MOTOR] {
                            let r = self.request;
                            (*r).io_Command = command as u16;
                            (*r).io_Flags = 0;
                            (*r).io_Data = null_mut();
                            (*r).io_Length = 0;
                            sys::SendIO(exec, r.cast());
                            self.wait();
                        }
                    }
                    sys::CloseDevice(exec, self.request.cast());
                }
                sys::DeleteIORequest(exec, self.request.cast());
            }
            if !self.port.is_null() { sys::exec::delete_port(self.port) }
        }
    }
}

impl IoDevice {
    /// Opens an exec device and unit with an owned reply port and request.
    ///
    /// Returns `None` if any resource cannot be created or the device rejects
    /// `OpenDevice`.
    pub fn open(name: &CStr, unit: u32) -> Option<Self> {
        Self::open_initialized(name, unit, |_| {})
    }

    /// Initialize device-specific request fields before OpenDevice reads them.
    pub(crate) fn open_initialized(name: &CStr, unit: u32, initialize: impl FnOnce(*mut t::IOStdReq)) -> Option<Self> {
        let exec = exec_base();
        let node = Reserved::<HeldDevice>::new()?;
        let mut held = HeldDevice { port: null_mut(), request: null_mut(), open: false, busy: false, flush: false };
        // SAFETY: each part is in `held` as soon as it exists, which gives
        // back what was made if a later step fails.
        unsafe {
            held.port = sys::CreateMsgPort(exec);
            if held.port.is_null() {
                return None;
            }
            held.request = sys::CreateIORequest(exec, held.port, REQUEST_BYTES).cast::<t::IOStdReq>();
            if held.request.is_null() {
                return None;
            }
            initialize(held.request);
            if sys::OpenDevice(exec, name.as_ptr().cast(), unit, held.request.cast(), 0) != 0 {
                return None;
            }
            held.open = true;
            let request = held.request;
            // SAFETY: a device depends on nothing the program frees first.
            Some(Self { request, held: node.list(held, Parent::NONE) })
        }
    }

    /// Run a command whose request layout extends IORequest rather than IOStdReq.
    ///
    /// # Safety
    /// `configure` must write only fields valid for the opened request; every
    /// pointer it installs must remain live until DoIO returns.
    pub(crate) unsafe fn do_raw_io(&mut self, command: u16, configure: impl FnOnce(*mut t::IORequest)) -> i8 {
        let request = self.request.cast::<t::IORequest>();
        // SAFETY: caller supplies a valid extended request and live payload.
        unsafe {
            (*request).io_Command = command;
            (*request).io_Flags = 0;
            (*request).io_Error = 0;
            configure(request);
            self.held.busy = true;
            let error = sys::DoIO(exec_base(), request) as i8;
            self.held.busy = false;
            error
        }
    }

    /// Send an extended request, run a bounded action, abort, and collect reply.
    ///
    /// # Safety
    /// `configure` must produce a valid request whose payload lives until
    /// WaitIO returns. `pending` must not reuse this request or its port.
    pub(crate) unsafe fn send_abort_raw(
        &mut self,
        command: u16,
        configure: impl FnOnce(*mut t::IORequest),
        pending: impl FnOnce(),
    ) -> (i8, u8) {
        let request = self.request.cast::<t::IORequest>();
        // SAFETY: this owner alone uses the live request and reply port.
        unsafe {
            (*request).io_Command = command;
            (*request).io_Flags = t::IOF_QUICK as u8;
            (*request).io_Error = 0;
            configure(request);
            self.held.busy = true;
            sys::SendIO(exec_base(), request);
            pending();
            sys::AbortIO(exec_base(), request);
            self.held.wait();
            self.held.busy = false;
            ((*request).io_Error, (*request).io_Flags)
        }
    }

    pub(crate) fn raw_request(&self) -> *mut t::IOStdReq { self.request }

    /// Runs one command synchronously; returns `(io_Error, io_Actual)`.
    ///
    /// # Safety
    /// `data` must be valid for what `command` does with `length` bytes.
    pub unsafe fn do_io(&mut self, command: u32, data: *mut c_void, length: u32, offset: u32) -> (i8, u32) {
        let r = self.request;
        // SAFETY: the request is open and idle because all I/O here is
        // synchronous; `busy` tells the program's end a command is running.
        unsafe {
            (*r).io_Command = command as u16;
            (*r).io_Flags = 0;
            (*r).io_Error = 0;
            (*r).io_Data = data;
            (*r).io_Length = length;
            (*r).io_Offset = offset;
            (*r).io_Actual = 0;
            self.held.busy = true;
            let err = sys::DoIO(exec_base(), r.cast()) as i8;
            self.held.busy = false;
            (err, (*r).io_Actual)
        }
    }

    /// Aborts and joins a synchronous request interrupted by program exit.
    pub(crate) fn abort_pending(&mut self) {
        // SAFETY: this owner has the only request and reply port.
        unsafe { self.held.abort_pending() }
    }

    /// Has the disk behind this device write out what it buffered and stop
    /// its motor before it is closed, however the program ends. For disk
    /// devices only: other devices give those command numbers other meanings.
    pub(crate) fn flush_on_close(&mut self) {
        self.held.flush = true;
    }
}
