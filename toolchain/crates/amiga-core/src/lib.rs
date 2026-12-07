//! Small RAII wrappers over `amiga-sys`: libraries, DOS, ports, and device I/O.
#![doc = include_str!("guide.md")]
#![no_std]
#![deny(missing_docs)]

extern crate alloc;

use amiga_sys::{self as sys, dos, exec_base, types as t};
use core::ffi::{CStr, c_void};
use core::fmt;
use core::ptr::null_mut;

mod driver;
mod device;
mod file;
mod args;
mod command;
mod instance;
mod semaphore;
mod worker;
pub use args::parse_command_line;
pub use driver::{DriverLoadError, DriverName, is_device_resident};
pub use device::{DeviceRegistration, DeviceTask};
pub use file::FileError;
pub use instance::{InstanceError, InstancePorts, forward_instance, public_port_exists};
pub use semaphore::{NamedSemaphore, SemaphoreError};
pub use worker::{Work, Worker, WorkerError};

/// AmigaDOS process return code for success.
pub const RETURN_OK: i32 = t::RETURN_OK as i32;
/// AmigaDOS process return code for a warning.
pub const RETURN_WARN: i32 = t::RETURN_WARN as i32;
/// AmigaDOS process return code for an error.
pub const RETURN_ERROR: i32 = t::RETURN_ERROR as i32;
/// AmigaDOS process return code for a fatal failure.
pub const RETURN_FAIL: i32 = t::RETURN_FAIL as i32;

/// Parses a nonempty ASCII decimal number, rejecting overflow.
pub fn parse_decimal_u32(s: &[u8]) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    s.iter().try_fold(0u32, |v, &c| {
        c.is_ascii_digit().then_some(())?;
        v.checked_mul(10)?.checked_add((c - b'0') as u32)
    })
}

/// An open exec library, closed on drop.
pub struct Library(*mut t::Library, bool);

impl Library {
    /// Opens `name` at `version` or newer; returns `None` when unavailable.
    pub fn open(name: &CStr, version: u32) -> Option<Self> {
        // SAFETY: `name` is NUL-terminated.
        let base = unsafe { sys::OpenLibrary(exec_base(), name.as_ptr().cast(), version) };
        (!base.is_null()).then_some(Self(base, true))
    }

    /// Returns the borrowed NDK library base pointer.
    ///
    /// Pointer becomes invalid when this guard is dropped.
    pub fn raw(&self) -> *mut t::Library { self.0 }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: opened in `open` and closed exactly once.
        if self.1 {
            unsafe { sys::CloseLibrary(exec_base(), self.0) }
        }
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

unsafe extern "C" {
    static __amiga_dos_base: u32;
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

/// Resumes a DOS handler on drop unless left inhibited for a reboot.
pub struct InhibitGuard<'a> {
    dos: &'a Dos,
    device: &'a CStr,
    resume: bool,
}

impl InhibitGuard<'_> {
    /// Keeps the handler stopped after the guard is dropped.
    pub fn leave_inhibited(mut self) { self.resume = false; }
}

impl Drop for InhibitGuard<'_> {
    fn drop(&mut self) {
        if self.resume { let _ = self.dos.set_inhibited(self.device, false); }
    }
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
        (base != 0).then_some(Self(Library(base as *mut t::Library, false)))
    }

    /// Opens `dos.library` at `version` or newer.
    pub fn open(version: u32) -> Option<Self> {
        Library::open(c"dos.library", version).map(Self)
    }

    /// Returns the borrowed DOS library base for raw NDK calls.
    pub fn raw(&self) -> dos::Base { self.base() }

    /// Pauses or resumes a DOS device handler. `device` must end in `:`.
    pub fn set_inhibited(&self, device: &CStr, inhibited: bool) -> bool {
        if !device.to_bytes().ends_with(b":") { return false; }
        // SAFETY: device is a NUL-terminated DOS name and this process owns the call.
        unsafe { sys::Inhibit(self.base(), device.as_ptr().cast(), if inhibited { -1 } else { 0 }) != 0 }
    }

    /// Inhibits a handler until the returned guard drops.
    pub fn inhibit<'a>(&'a self, device: &'a CStr) -> Result<InhibitGuard<'a>, FormatError> {
        self.set_inhibited(device, true).then_some(InhibitGuard { dos: self, device, resume: true })
            .ok_or(FormatError::Inhibit)
    }

    /// Formats an existing DOS mount; always attempts to resume it afterward.
    pub fn format_volume(&self, device: &CStr, volume: &CStr, kind: u32) -> Result<(), FormatError> {
        let path = device.to_bytes();
        let label = volume.to_bytes();
        if !path.ends_with(b":") || path.len() < 2 || label.is_empty() || label.len() > 30
            || label.contains(&b':') || label.contains(&b'/') {
            return Err(FormatError::InvalidName);
        }
        let base = self.base();
        // SAFETY: both names are NUL-terminated; this process owns the DOS call.
        unsafe {
            if !self.set_inhibited(device, true) {
                return Err(FormatError::Inhibit);
            }
            let formatted = sys::Format(base, device.as_ptr().cast(), volume.as_ptr().cast(), kind) != 0;
            let resumed = self.set_inhibited(device, false);
            if !resumed { Err(FormatError::Uninhibit) }
            else if !formatted { Err(FormatError::Format) }
            else { Ok(()) }
        }
    }

    fn base(&self) -> dos::Base {
        self.0.0 as dos::Base
    }

    /// Writes to the process's standard output.
    pub fn print(&self, text: &[u8]) {
        let _ = self.stdout().write_bytes(text);
    }

    /// Byte and `core::fmt::Write` output to the process's standard output.
    pub fn stdout(&self) -> DosWriter<'_> {
        // SAFETY: Output returns this process's standard output handle.
        let handle = unsafe { sys::Output(self.base()) };
        DosWriter { dos: self, handle }
    }

    /// Byte and `core::fmt::Write` output to the process's standard error.
    pub fn stderr(&self) -> DosWriter<'_> {
        // SAFETY: ErrorOutput returns this process's standard error handle.
        let handle = t::BPTR(unsafe { sys::ErrorOutput(self.base()) } as _);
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
        // SAFETY: name is NUL-terminated; Close is paired in File::drop.
        let handle =
            unsafe { sys::Open(self.base(), name.as_ptr().cast(), t::MODE_OLDFILE as i32) };
        (!handle.is_null()).then_some(File { dos: self, handle })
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
        // SAFETY: released by DeviceList::drop.
        let head = unsafe { sys::LockDosList(self.base(), DEVICE_LIST_READ) };
        (!head.is_null()).then_some(DeviceList { dos: self, cur: head, left: 256 })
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

/// Open AmigaDOS file, closed when dropped.
pub struct File<'a> {
    dos: &'a Dos,
    handle: t::BPTR,
}

impl File<'_> {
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

impl Drop for File<'_> {
    fn drop(&mut self) {
        // SAFETY: Open succeeded and this value owns the handle.
        unsafe { sys::Close(self.dos.base(), self.handle) };
    }
}

const DEVICE_LIST_READ: u32 = t::LDF_DEVICES | t::LDF_READ;

/// A locked walk over DOS devices, bounded so a damaged list cannot hang it.
pub struct DeviceList<'a> {
    dos: &'a Dos,
    cur: *mut t::DosList,
    left: u32,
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

impl Drop for DeviceList<'_> {
    fn drop(&mut self) {
        // SAFETY: paired with LockDosList in `lock_devices`.
        unsafe { sys::UnLockDosList(self.dos.base(), DEVICE_LIST_READ) }
    }
}

struct Port(*mut t::MsgPort);

impl Drop for Port {
    fn drop(&mut self) {
        // SAFETY: created by CreateMsgPort and deleted once.
        unsafe { sys::DeleteMsgPort(exec_base(), self.0) }
    }
}

// Request::drop deletes the request; the port field is then dropped after it.
struct Request(*mut t::IOStdReq, #[allow(dead_code)] Port);

impl Drop for Request {
    fn drop(&mut self) {
        // SAFETY: created by CreateIORequest and deleted once.
        unsafe { sys::DeleteIORequest(exec_base(), self.0.cast()) }
    }
}

/// Larger than any standard IORequest: OpenDevice on an arbitrary device writes
/// its own defaults, and an IOExtTD-sized buffer would let it corrupt the heap.
const REQUEST_BYTES: u32 = 256;

/// An opened exec device with its reply port and request.
pub struct IoDevice(Request);

impl IoDevice {
    /// Opens an exec device and unit with an owned reply port and request.
    ///
    /// Returns `None` if any resource cannot be created or the device rejects
    /// `OpenDevice`.
    pub fn open(name: &CStr, unit: u32) -> Option<Self> {
        let exec = exec_base();
        // SAFETY: each resource is owned by a guard as soon as it exists.
        unsafe {
            let port = sys::CreateMsgPort(exec);
            if port.is_null() {
                return None;
            }
            let port = Port(port);
            let req = sys::CreateIORequest(exec, port.0, REQUEST_BYTES).cast::<t::IOStdReq>();
            if req.is_null() {
                return None;
            }
            let request = Request(req, port);
            if sys::OpenDevice(exec, name.as_ptr().cast(), unit, req.cast(), 0) != 0 {
                return None;
            }
            Some(Self(request))
        }
    }

    /// Runs one command synchronously; returns `(io_Error, io_Actual)`.
    ///
    /// # Safety
    /// `data` must be valid for what `command` does with `length` bytes.
    pub unsafe fn do_io(&mut self, command: u32, data: *mut c_void, length: u32, offset: u32) -> (i8, u32) {
        let r = self.0.0;
        // SAFETY: the request is open and idle because all I/O here is synchronous.
        unsafe {
            (*r).io_Command = command as u16;
            (*r).io_Data = data;
            (*r).io_Length = length;
            (*r).io_Offset = offset;
            (*r).io_Actual = 0;
            let err = sys::DoIO(exec_base(), r.cast()) as i8;
            (err, (*r).io_Actual)
        }
    }
}

impl Drop for IoDevice {
    fn drop(&mut self) {
        // SAFETY: OpenDevice succeeded, and no request is outstanding.
        unsafe { sys::CloseDevice(exec_base(), self.0.0.cast()) }
    }
}

/// Allocates zeroed public memory that remembers its size, for buffers whose
/// ownership moves into a longer-lived structure.
pub fn sized_alloc(n: u32) -> *mut u8 {
    let Some(total) = n.checked_add(4) else { return null_mut() };
    // SAFETY: the allocation holds the size header plus `n` bytes.
    unsafe {
        let p = sys::AllocMem(exec_base(), total, t::MEMF_PUBLIC | t::MEMF_CLEAR).cast::<u32>();
        if p.is_null() {
            return null_mut();
        }
        p.write(total);
        p.add(1).cast()
    }
}

/// Frees a `sized_alloc` buffer. Null is ignored.
///
/// # Safety
/// `p` is null or came from `sized_alloc` and is not used again.
pub unsafe fn sized_free(p: *mut u8) {
    if p.is_null() {
        return;
    }
    // SAFETY: the header sits immediately before the buffer.
    unsafe {
        let head = p.cast::<u32>().sub(1);
        sys::FreeMem(exec_base(), head.cast(), head.read());
    }
}
