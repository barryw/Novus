use super::Dos;
use amiga_sys::{self as sys, types as t};
use alloc::vec::Vec;
use core::ffi::CStr;
use core::fmt;

/// Failure from a high-level AmigaDOS file operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileError {
    /// Open or path lookup failed.
    Open,
    /// File seek failed.
    Seek,
    /// File exceeds the caller's size limit, the DOS count range, or the
    /// memory free to read it into.
    Size,
    /// File read failed or ended early.
    Read,
    /// File write or close failed.
    Write,
    /// New file would overwrite an existing path.
    Exists,
    /// Rename failed.
    Rename,
    /// Delete failed.
    Delete,
    /// Directory creation failed.
    CreateDir,
    /// Filesystem change notification could not start.
    Notify,
}

/// Failure to ask a path's filesystem handler to commit dirty buffers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VolumeFlushError {
    /// `GetDeviceProc` requires dos.library 36 or newer.
    DosTooOld,
    /// Path has no available handler; contains the AmigaDOS error code.
    Device(i32),
    /// Handler rejected `ACTION_FLUSH`; contains the AmigaDOS error code.
    Handler(i32),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Open => "cannot open file",
            Self::Seek => "cannot seek file",
            Self::Size => "file exceeds size limit",
            Self::Read => "cannot read file",
            Self::Write => "cannot write file",
            Self::Exists => "file already exists",
            Self::Rename => "cannot rename file",
            Self::Delete => "cannot delete file",
            Self::CreateDir => "cannot create directory",
            Self::Notify => "cannot watch file",
        })
    }
}

impl Dos {
    /// Sends `ACTION_FLUSH` to the filesystem handler for `path`.
    ///
    /// This commits the handler's dirty buffers as far as that handler
    /// supports; it is distinct from flushing one open file stream. Missing
    /// volumes return an error without opening an interactive requester.
    pub fn flush_volume(&self, path: &CStr) -> Result<(), VolumeFlushError> {
        // SAFETY: this DOS handle keeps its library base open.
        if unsafe { (*self.raw()).dl_lib.lib_Version } < 36 {
            return Err(VolumeFlushError::DosTooOld);
        }
        let base = self.raw();
        // SAFETY: GetDeviceProc owns the returned record until FreeDeviceProc;
        // DoPkt0 is synchronous and uses its live handler port.
        self.without_requesters(|| unsafe {
            let device = sys::GetDeviceProc(base, path.as_ptr().cast(), core::ptr::null_mut());
            if device.is_null() { return Err(VolumeFlushError::Device(sys::IoErr(base))); }
            let port = (*device).dvp_Port;
            if port.is_null() {
                let error = sys::IoErr(base);
                sys::FreeDeviceProc(base, device);
                return Err(VolumeFlushError::Device(error));
            }
            sys::SetIoErr(base, 0);
            let result = sys::DoPkt0(base, port, t::ACTION_FLUSH as i32);
            let error = sys::IoErr(base);
            sys::FreeDeviceProc(base, device);
            if result == 0 { Err(VolumeFlushError::Handler(error)) } else { Ok(()) }
        })
    }

    /// Creates a directory and releases its lock before returning.
    pub fn create_dir(&self, name: &CStr) -> Result<(), FileError> {
        // SAFETY: the returned lock belongs to this process and is released here.
        unsafe {
            let lock = sys::CreateDir(self.raw(), name.as_ptr().cast());
            if lock.is_null() { return Err(FileError::CreateDir); }
            sys::UnLock(self.raw(), lock);
        }
        Ok(())
    }

    /// Runs `body` while a filesystem change signal is active. Notification
    /// and its signal end before DOS closes, including on early return.
    pub fn with_change_signal<R>(&self, name: &CStr, body: impl FnOnce(u32) -> R) -> Result<R, FileError> {
        let dos = sys::Dos::open(37).map_err(|_| FileError::Notify)?;
        let notify = dos.StartNotify(name, sys::dos::NotifyBy::Signal, 0, 0)
            .map_err(|_| FileError::Notify)?;
        Ok(body(notify.signal_mask()))
    }

    /// Checks whether an AmigaDOS path exists, preserving lookup errors.
    pub fn path_exists(&self, name: &CStr) -> Result<bool, FileError> {
        // SAFETY: lock is released before returning.
        unsafe {
            let lock = sys::Lock(self.raw(), name.as_ptr().cast(), t::ACCESS_READ);
            if !lock.is_null() {
                sys::UnLock(self.raw(), lock);
                Ok(true)
            } else if sys::IoErr(self.raw()) == t::ERROR_OBJECT_NOT_FOUND as i32 {
                Ok(false)
            } else {
                Err(FileError::Open)
            }
        }
    }

    /// Reads a file if present, distinguishing a missing file from an I/O failure.
    pub fn read_optional_file(&self, name: &CStr, max_bytes: usize) -> Result<Option<Vec<u8>>, FileError> {
        match self.read_file(name, max_bytes) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(FileError::Open) if unsafe { sys::IoErr(self.raw()) } == t::ERROR_OBJECT_NOT_FOUND as i32 => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Reads a regular AmigaDOS file into memory, with a hard size limit.
    pub fn read_file(&self, name: &CStr, max_bytes: usize) -> Result<Vec<u8>, FileError> {
        let base = self.raw();
        // SAFETY: NUL-terminated path and DOS-owned handle; every exit closes it.
        unsafe {
            let handle = sys::Open(base, name.as_ptr().cast(), t::MODE_OLDFILE as i32);
            if handle.is_null() { return Err(FileError::Open); }
            let result = (|| {
                if sys::Seek(base, handle, 0, t::OFFSET_END as i32) < 0 { return Err(FileError::Seek); }
                let length = sys::Seek(base, handle, 0, t::OFFSET_BEGINNING);
                if length < 0 { return Err(FileError::Seek); }
                if length as usize > max_bytes { return Err(FileError::Size); }
                // A failed allocation would end the program with the file
                // still open, and locked against writers until a reboot.
                let mut bytes = Vec::new();
                if bytes.try_reserve_exact(length as usize).is_err() { return Err(FileError::Size); }
                bytes.resize(length as usize, 0);
                let mut offset = 0;
                while offset < bytes.len() {
                    let count = sys::Read(base, handle, bytes.as_mut_ptr().add(offset).cast(),
                        (bytes.len() - offset) as i32);
                    if count <= 0 { return Err(FileError::Read); }
                    offset += count as usize;
                }
                Ok(bytes)
            })();
            sys::Close(base, handle);
            result
        }
    }

    /// Writes a new AmigaDOS file, refusing a name already present.
    pub fn write_new_file(&self, name: &CStr, bytes: &[u8]) -> Result<(), FileError> {
        if self.path_exists(name)? { return Err(FileError::Exists); }
        self.write_file(name, bytes)
    }

    /// Writes a file, replacing its old contents. Use a staged name before
    /// replacing settings that must survive a failed write.
    pub fn write_file(&self, name: &CStr, bytes: &[u8]) -> Result<(), FileError> {
        if bytes.len() > i32::MAX as usize { return Err(FileError::Size); }
        let base = self.raw();
        // SAFETY: DOS owns handles; every exit closes the opened file.
        unsafe {
            let handle = sys::Open(base, name.as_ptr().cast(), t::MODE_NEWFILE as i32);
            if handle.is_null() { return Err(FileError::Open); }
            let mut offset = 0;
            while offset < bytes.len() {
                let count = sys::Write(base, handle, bytes.as_ptr().add(offset).cast(),
                    (bytes.len() - offset) as i32);
                if count <= 0 { sys::Close(base, handle); return Err(FileError::Write); }
                offset += count as usize;
            }
            if sys::Close(base, handle) == 0 { return Err(FileError::Write); }
            Ok(())
        }
    }

    /// Renames `old` to `new` using AmigaDOS `Rename`.
    pub fn rename_file(&self, old: &CStr, new: &CStr) -> Result<(), FileError> {
        // SAFETY: both paths are NUL-terminated.
        (unsafe { sys::Rename(self.raw(), old.as_ptr().cast(), new.as_ptr().cast()) } != 0)
            .then_some(()).ok_or(FileError::Rename)
    }

    /// Checks whether two paths resolve to the same AmigaDOS lock.
    ///
    /// Both locks are released before return; lookup failures are errors.
    pub fn same_lock(&self, a: &CStr, b: &CStr) -> Result<bool, FileError> {
        // SAFETY: both locks are released on every path.
        unsafe {
            let first = sys::Lock(self.raw(), a.as_ptr().cast(), t::ACCESS_READ);
            if first.is_null() { return Err(FileError::Open); }
            let second = sys::Lock(self.raw(), b.as_ptr().cast(), t::ACCESS_READ);
            let same = !second.is_null() && sys::SameLock(self.raw(), first, second) == t::LOCK_SAME as i32;
            if !second.is_null() { sys::UnLock(self.raw(), second); }
            sys::UnLock(self.raw(), first);
            if second.is_null() { Err(FileError::Open) } else { Ok(same) }
        }
    }

    /// Deletes a file, returning [`FileError::Delete`] on failure.
    pub fn remove_file(&self, name: &CStr) -> Result<(), FileError> {
        self.delete_file(name).then_some(()).ok_or(FileError::Delete)
    }

    /// Deletes a file, returning `false` if AmigaDOS rejects the operation.
    pub fn delete_file(&self, name: &CStr) -> bool {
        // SAFETY: path is NUL-terminated and DOS owns the file.
        unsafe { sys::DeleteFile(self.raw(), name.as_ptr().cast()) != 0 }
    }
}
