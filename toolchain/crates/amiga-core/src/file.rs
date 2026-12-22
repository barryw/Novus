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

impl core::error::Error for FileError {}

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

    /// Write and close a staged file before publishing it under `name`.
    /// A sibling `name.tmp` directory serializes writers using this method.
    /// Refuses directories, protected files and occupied staging directories.
    /// AmigaDOS cannot rename over a file: its old name is briefly absent.
    /// If rollback fails, the original remains in `name.tmp/old`.
    pub fn replace_file_with<T, E: From<FileError>>(
        &self,
        name: &CStr,
        write: impl FnOnce(&crate::File<'_>) -> Result<T, E>,
    ) -> Result<T, E> {
        use alloc::ffi::CString;
        fn append(name: &CStr, suffix: &[u8]) -> Result<CString, FileError> {
            let mut bytes = Vec::new();
            bytes.try_reserve_exact(name.to_bytes().len() + suffix.len() + 1)
                .map_err(|_| FileError::Size)?;
            bytes.extend_from_slice(name.to_bytes());
            bytes.extend_from_slice(suffix);
            CString::new(bytes).map_err(|_| FileError::Open)
        }
        if matches!(name.to_bytes().last(), None | Some(b':' | b'/')) {
            return Err(FileError::Open.into());
        }
        let stage = append(name, b".tmp")?;
        let new = append(&stage, b"/new")?;
        let old = append(&stage, b"/old")?;
        self.create_dir(&stage)?;
        let result = (|| {
            let file = self.open_write_new(&new)?;
            let value = write(&file)?;
            file.finish()?;
            if !self.path_exists(name)? {
                self.rename_file(&new, name)?;
                return Ok(value);
            }

            // Only move a writable, deletable regular file out of the way.
            let dos = sys::Dos::open(37).map_err(|_| FileError::Open)?;
            let replaceable = |path: &CStr| -> Result<(), FileError> {
                let lock = dos.Lock(path, sys::dos::Access::Write).map_err(|_| FileError::Rename)?;
                let info = dos.Examine(&lock).map_err(|_| FileError::Rename)?;
                if info.fib_DirEntryType != t::ST_FILE ||
                    info.fib_Protection & (t::FIBF_WRITE | t::FIBF_DELETE) as i32 != 0 {
                    return Err(FileError::Rename);
                }
                Ok(())
            };
            replaceable(name)?;
            self.rename_file(name, &old)?;
            if let Err(err) = replaceable(&old).and_then(|()| self.rename_file(&new, name)) {
                self.rename_file(&old, name)?;
                return Err(err.into());
            }
            if !self.delete_file(&old) { return Err(FileError::Delete.into()); }
            Ok(value)
        })();
        if self.path_exists(&new)? && !self.delete_file(&new) {
            return Err(FileError::Delete.into());
        }
        // A failed rollback or backup deletion leaves the recovery drawer intact.
        if !self.delete_file(&stage) && result.is_ok() { return Err(FileError::Delete.into()); }
        result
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

    /// Checks each component through its parent drawer, without following a
    /// filesystem link. Returns an error if any component is missing.
    pub fn path_has_link_no_follow(&self, name: &CStr) -> Result<bool, FileError> {
        let path = name.to_bytes();
        let colon = path.iter().position(|&b| b == b':').ok_or(FileError::Open)?;
        if colon == 0 || path.len() >= 512 || colon + 1 == path.len() {
            return Err(FileError::Open);
        }
        let mut parent = [0u8; 512];
        let volume_end = colon + 1;
        let mut length = volume_end;
        parent[..length].copy_from_slice(&path[..length]);
        for component in path[length..].split(|&b| b == b'/') {
            if component.is_empty() || component.contains(&b':') {
                return Err(FileError::Open);
            }
            let directory =
                CStr::from_bytes_with_nul(&parent[..=length]).map_err(|_| FileError::Open)?;
            let kind = self.direct_entry_type(directory, component)?;
            if kind == t::ST_SOFTLINK as i32
                || kind == t::ST_LINKDIR as i32
                || kind == t::ST_LINKFILE as i32
            {
                return Ok(true);
            }
            if length != volume_end {
                parent[length] = b'/';
                length += 1;
            }
            parent[length..length + component.len()].copy_from_slice(component);
            length += component.len();
            parent[length] = 0;
        }
        Ok(false)
    }

    fn direct_entry_type(&self, parent: &CStr, child: &[u8]) -> Result<i32, FileError> {
        let base = self.raw();
        // SAFETY: the parent lock stays live during Examine/ExNext, and the
        // FileInfoBlock is aligned and contains only plain C fields.
        unsafe {
            let lock = sys::Lock(base, parent.as_ptr().cast(), t::ACCESS_READ);
            if lock.is_null() {
                return Err(FileError::Open);
            }
            #[repr(C, align(4))]
            struct AlignedFib(t::FileInfoBlock);
            let mut storage = AlignedFib(core::mem::zeroed());
            let fib = &mut storage.0;
            let result = if sys::Examine(base, lock, fib) == 0 {
                Err(FileError::Open)
            } else {
                loop {
                    if sys::ExNext(base, lock, fib) == 0 {
                        break Err(FileError::Open);
                    }
                    let name = &fib.fib_FileName;
                    let Some(size) = name.iter().position(|&b| b == 0) else {
                        break Err(FileError::Open);
                    };
                    if size == child.len()
                        && child.iter().zip(name).all(|(&a, &b)| {
                            a.to_ascii_lowercase() == (b as u8).to_ascii_lowercase()
                        })
                    {
                        break Ok(fib.fib_DirEntryType);
                    }
                }
            };
            sys::UnLock(base, lock);
            result
        }
    }

    /// Sets AmigaDOS protection bits on a staged file.
    pub fn set_protection(&self, name: &CStr, bits: u32) -> Result<(), FileError> {
        // SAFETY: name is NUL-terminated and the DOS base remains open.
        (unsafe { sys::SetProtection(self.raw(), name.as_ptr().cast(), bits as i32) } != 0)
            .then_some(())
            .ok_or(FileError::Write)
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
