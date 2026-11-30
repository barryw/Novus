use crate::ffi::OsString;
use crate::fmt;
use crate::fs::{self, TryLockError};
use crate::io::{self, BorrowedCursor, IoSlice, IoSliceMut, SeekFrom};
use crate::path::{Path, PathBuf};
use crate::sync::Arc;
pub use crate::sys::fs::common::{Dir, ExtraHomeDirs, ExtraMediaDirs, exists, remove_dir_all};
use crate::sys::pal::syscall::{self as sys, FileInfoBlock, addr};
use crate::sys::pal::{
    ERROR_NO_MORE_ENTRIES, ERROR_OBJECT_EXISTS, ERROR_OBJECT_NOT_FOUND, SHARED_LOCK, from_native,
    native_path, read_system_name, to_native,
};
use crate::sys::time::SystemTime;

const MODE_READWRITE: u32 = 1004;
const MODE_OLDFILE: u32 = 1005;
const MODE_NEWFILE: u32 = 1006;
const OFFSET_BEGINNING: i32 = -1;
const OFFSET_CURRENT: i32 = 0;
const OFFSET_END: i32 = 1;
const ST_SOFTLINK: i32 = 3;
// Protection bits are active-low: a set bit denies the operation.
const FIBF_WRITE: u32 = 1 << 2;
const RECORD_LENGTH: u32 = i32::MAX as u32;
const REC_EXCLUSIVE: u32 = 0;
const REC_EXCLUSIVE_IMMED: u32 = 1;
const REC_SHARED: u32 = 2;
const REC_SHARED_IMMED: u32 = 3;
const ERROR_LOCK_COLLISION: i32 = 241;
const ERROR_LOCK_TIMEOUT: i32 = 242;

const FILE_TOO_LARGE: io::Error =
    io::const_error!(io::ErrorKind::InvalidInput, "AmigaDOS file offsets are limited to 2 GiB");

fn check(succeeded: u32) -> io::Result<()> {
    if succeeded != 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

fn name_of(info: &FileInfoBlock) -> OsString {
    let end = info.file_name.iter().position(|&byte| byte == 0).unwrap_or(info.file_name.len());
    from_native(&info.file_name[..end])
}

pub struct File {
    handle: Arc<Handle>,
    readable: bool,
    writable: bool,
}

struct Handle(u32);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the last File owner closes this handle once.
        unsafe { sys::close(self.0) };
    }
}

#[derive(Clone)]
pub struct FileAttr {
    size: u64,
    protection: u32,
    file_type: FileType,
    modified: SystemTime,
}

impl From<&FileInfoBlock> for FileAttr {
    fn from(info: &FileInfoBlock) -> FileAttr {
        FileAttr {
            size: u64::from(info.size),
            protection: info.protection,
            file_type: FileType {
                directory: info.dir_entry_type > 0 && info.dir_entry_type != ST_SOFTLINK,
                soft_link: info.dir_entry_type == ST_SOFTLINK,
            },
            modified: SystemTime::from_date(&info.date),
        }
    }
}

impl FileAttr {
    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn perm(&self) -> FilePermissions {
        FilePermissions { protection: self.protection }
    }

    pub fn file_type(&self) -> FileType {
        self.file_type
    }

    pub fn modified(&self) -> io::Result<SystemTime> {
        Ok(self.modified)
    }

    pub fn accessed(&self) -> io::Result<SystemTime> {
        Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS file metadata has no access time"))
    }

    pub fn created(&self) -> io::Result<SystemTime> {
        Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS file metadata has no creation time"))
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FilePermissions {
    protection: u32,
}

impl FilePermissions {
    pub fn readonly(&self) -> bool {
        self.protection & FIBF_WRITE != 0
    }

    pub fn set_readonly(&mut self, readonly: bool) {
        if readonly {
            self.protection |= FIBF_WRITE;
        } else {
            self.protection &= !FIBF_WRITE;
        }
    }
}

#[derive(Copy, Clone, Debug, Default)]
pub struct FileTimes {
    accessed: bool,
    modified: Option<SystemTime>,
}

impl FileTimes {
    // AmigaOS stores only a modification time.
    pub fn set_accessed(&mut self, _time: SystemTime) {
        self.accessed = true;
    }

    pub fn set_modified(&mut self, time: SystemTime) {
        self.modified = Some(time);
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub struct FileType {
    directory: bool,
    soft_link: bool,
}

impl FileType {
    pub fn is_dir(&self) -> bool {
        self.directory
    }

    pub fn is_file(&self) -> bool {
        !self.directory && !self.soft_link
    }

    pub fn is_symlink(&self) -> bool {
        self.soft_link
    }
}

pub struct ReadDir {
    lock: u32,
    info: Box<FileInfoBlock>,
    root: PathBuf,
    finished: bool,
}

impl Drop for ReadDir {
    fn drop(&mut self) {
        // SAFETY: the lock is held and owned by this iterator.
        unsafe { sys::unlock(self.lock) };
    }
}

impl ReadDir {
    pub fn dir(&self) -> io::Result<Dir> {
        Dir::open_for_traversal(&self.root)
    }
}

impl fmt::Debug for ReadDir {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("ReadDir").field(&self.root).finish()
    }
}

impl Iterator for ReadDir {
    type Item = io::Result<DirEntry>;

    fn next(&mut self) -> Option<io::Result<DirEntry>> {
        if self.finished {
            return None;
        }
        // SAFETY: the lock is held and `info` was initialized by Examine.
        let advanced = unsafe { sys::ex_next(self.lock, addr(&raw mut *self.info)) } != 0;
        if !advanced {
            self.finished = true;
            // SAFETY: IoErr has no preconditions.
            let code = unsafe { sys::io_err() };
            return (code != ERROR_NO_MORE_ENTRIES).then(|| Err(io::Error::from_raw_os_error(code as i32)));
        }
        Some(Ok(DirEntry {
            root: self.root.clone(),
            name: name_of(&self.info),
            attr: FileAttr::from(&*self.info),
        }))
    }
}

pub struct DirEntry {
    root: PathBuf,
    name: OsString,
    attr: FileAttr,
}

impl DirEntry {
    pub fn path(&self) -> PathBuf {
        self.root.join(&self.name)
    }

    pub fn file_name(&self) -> OsString {
        self.name.clone()
    }

    pub fn metadata(&self) -> io::Result<FileAttr> {
        if self.attr.file_type.soft_link { stat(&self.path()) } else { Ok(self.attr.clone()) }
    }

    pub fn file_type(&self) -> io::Result<FileType> {
        Ok(self.attr.file_type)
    }
}

#[derive(Clone, Debug)]
pub struct OpenOptions {
    read: bool,
    write: bool,
    append: bool,
    truncate: bool,
    create: bool,
    create_new: bool,
}

impl OpenOptions {
    pub fn new() -> OpenOptions {
        OpenOptions { read: false, write: false, append: false, truncate: false, create: false, create_new: false }
    }

    pub fn read(&mut self, read: bool) {
        self.read = read;
    }

    pub fn write(&mut self, write: bool) {
        self.write = write;
    }

    pub fn append(&mut self, append: bool) {
        self.append = append;
    }

    pub fn truncate(&mut self, truncate: bool) {
        self.truncate = truncate;
    }

    pub fn create(&mut self, create: bool) {
        self.create = create;
    }

    pub fn create_new(&mut self, create_new: bool) {
        self.create_new = create_new;
    }
}

impl File {
    pub(crate) fn raw_handle(&self) -> u32 { self.handle.0 }

    pub fn open(path: &Path, options: &OpenOptions) -> io::Result<File> {
        let writable = options.write || options.append;
        let invalid = (!options.read && !writable)
            || ((options.truncate || options.create || options.create_new) && !writable)
            || (options.truncate && options.append && !options.create_new);
        if invalid {
            return Err(io::const_error!(io::ErrorKind::InvalidInput, "invalid open options"));
        }
        if options.append {
            return Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS cannot guarantee atomic append"));
        }

        let name = native_path(path)?;
        if options.create_new {
            // SAFETY: `name` is a valid NUL-terminated string.
            unsafe {
                let lock = sys::lock(addr(name.as_ptr()), SHARED_LOCK);
                if lock != 0 {
                    sys::unlock(lock);
                    return Err(io::Error::from_raw_os_error(ERROR_OBJECT_EXISTS as i32));
                }
                if sys::io_err() != ERROR_OBJECT_NOT_FOUND {
                    return Err(io::Error::last_os_error());
                }
            }
            return Err(io::Error::new(io::ErrorKind::Unsupported, "AmigaDOS cannot create files exclusively"));
        }

        let mode = if options.create && options.truncate {
            MODE_NEWFILE
        } else if options.create {
            MODE_READWRITE
        } else {
            MODE_OLDFILE
        };
        // SAFETY: `name` is a valid NUL-terminated string.
        let handle = unsafe { sys::open(addr(name.as_ptr()), mode) };
        if handle == 0 {
            return Err(io::Error::last_os_error());
        }

        let file = File { handle: Arc::new(Handle(handle)), readable: options.read, writable };
        if options.truncate && mode == MODE_OLDFILE {
            file.truncate(0)?;
        }
        Ok(file)
    }

    pub fn file_attr(&self) -> io::Result<FileAttr> {
        let mut info = FileInfoBlock::new();
        // SAFETY: the handle is open and `info` is longword aligned.
        check(unsafe { sys::examine_fh(self.handle.0, addr(&raw mut info)) })?;
        Ok(FileAttr::from(&info))
    }

    pub fn fsync(&self) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "AmigaDOS cannot guarantee durable file sync"))
    }

    pub fn datasync(&self) -> io::Result<()> {
        self.fsync()
    }

    pub fn lock(&self) -> io::Result<()> {
        self.lock_record(REC_EXCLUSIVE, u32::MAX)
    }

    pub fn lock_shared(&self) -> io::Result<()> {
        self.lock_record(REC_SHARED, u32::MAX)
    }

    pub fn try_lock(&self) -> Result<(), TryLockError> {
        self.try_lock_record(REC_EXCLUSIVE_IMMED)
    }

    pub fn try_lock_shared(&self) -> Result<(), TryLockError> {
        self.try_lock_record(REC_SHARED_IMMED)
    }

    pub fn unlock(&self) -> io::Result<()> {
        check(unsafe { sys::unlock_record(self.handle.0, 0, RECORD_LENGTH) })
    }

    fn lock_record(&self, mode: u32, timeout: u32) -> io::Result<()> {
        check(unsafe { sys::lock_record(self.handle.0, 0, RECORD_LENGTH, mode, timeout) })
    }

    fn try_lock_record(&self, mode: u32) -> Result<(), TryLockError> {
        match self.lock_record(mode, 0) {
            Ok(()) => Ok(()),
            Err(error) if matches!(error.raw_os_error(), Some(ERROR_LOCK_COLLISION | ERROR_LOCK_TIMEOUT)) => {
                Err(TryLockError::WouldBlock)
            }
            Err(error) => Err(TryLockError::Error(error)),
        }
    }

    pub fn truncate(&self, size: u64) -> io::Result<()> {
        let size = i32::try_from(size).map_err(|_| FILE_TOO_LARGE)?;
        // SAFETY: the handle is open.
        let result = unsafe { sys::set_file_size(self.handle.0, size as u32, OFFSET_BEGINNING as u32) } as i32;
        if result < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }

    pub fn read(&self, buffer: &mut [u8]) -> io::Result<usize> {
        if !self.readable {
            return Err(io::const_error!(io::ErrorKind::PermissionDenied, "file is not open for reading"));
        }
        let length = buffer.len().min(i32::MAX as usize) as u32;
        // SAFETY: the handle is open and the buffer is writable for `length`.
        let count = unsafe { sys::read(self.handle.0, addr(buffer.as_mut_ptr()), length) } as i32;
        if count < 0 { Err(io::Error::last_os_error()) } else { Ok(count as usize) }
    }

    pub fn read_vectored(&self, buffers: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        crate::io::default_read_vectored(|buffer| self.read(buffer), buffers)
    }

    pub fn is_read_vectored(&self) -> bool {
        false
    }

    pub fn read_buf(&self, cursor: BorrowedCursor<'_, u8>) -> io::Result<()> {
        crate::io::default_read_buf(|buffer| self.read(buffer), cursor)
    }

    pub fn write(&self, buffer: &[u8]) -> io::Result<usize> {
        if !self.writable {
            return Err(io::const_error!(io::ErrorKind::PermissionDenied, "file is not open for writing"));
        }
        let length = buffer.len().min(i32::MAX as usize) as u32;
        // SAFETY: the handle is open and the buffer is readable for `length`.
        let count = unsafe { sys::write(self.handle.0, addr(buffer.as_ptr()), length) } as i32;
        if count < 0 { Err(io::Error::last_os_error()) } else { Ok(count as usize) }
    }

    pub fn write_vectored(&self, buffers: &[IoSlice<'_>]) -> io::Result<usize> {
        crate::io::default_write_vectored(|buffer| self.write(buffer), buffers)
    }

    pub fn is_write_vectored(&self) -> bool {
        false
    }

    pub fn flush(&self) -> io::Result<()> {
        check(unsafe { sys::flush(self.handle.0) })
    }

    pub fn seek(&self, position: SeekFrom) -> io::Result<u64> {
        let (offset, mode) = match position {
            SeekFrom::Start(offset) => (i32::try_from(offset).map_err(|_| FILE_TOO_LARGE)?, OFFSET_BEGINNING),
            SeekFrom::End(offset) => (i32::try_from(offset).map_err(|_| FILE_TOO_LARGE)?, OFFSET_END),
            SeekFrom::Current(offset) => (i32::try_from(offset).map_err(|_| FILE_TOO_LARGE)?, OFFSET_CURRENT),
        };
        // SAFETY: the handle is open. Seek returns the old position or -1.
        if unsafe { sys::seek(self.handle.0, offset as u32, mode as u32) } as i32 == -1 {
            return Err(io::Error::last_os_error());
        }
        self.tell()
    }

    pub fn size(&self) -> Option<io::Result<u64>> {
        Some(self.file_attr().map(|attr| attr.size))
    }

    pub fn tell(&self) -> io::Result<u64> {
        // SAFETY: the handle is open. A zero relative seek reports the position.
        let position = unsafe { sys::seek(self.handle.0, 0, OFFSET_CURRENT as u32) } as i32;
        if position < 0 { Err(io::Error::last_os_error()) } else { Ok(position as u64) }
    }

    pub fn duplicate(&self) -> io::Result<File> {
        Ok(File {
            handle: Arc::clone(&self.handle),
            readable: self.readable,
            writable: self.writable,
        })
    }

    fn system_name(&self) -> io::Result<Vec<u8>> {
        // SAFETY: the handle is open for the duration of the closure.
        let name = read_system_name(|buffer, length| unsafe { sys::name_from_fh(self.handle.0, buffer, length) })?;
        to_native(&name)
    }

    pub fn set_permissions(&self, permissions: FilePermissions) -> io::Result<()> {
        let name = self.system_name()?;
        // SAFETY: `name` is a valid NUL-terminated string.
        check(unsafe { sys::set_protection(addr(name.as_ptr()), permissions.protection) })
    }

    pub fn set_times(&self, times: FileTimes) -> io::Result<()> {
        set_native_times(&self.system_name()?, times)
    }
}

fn set_native_times(name: &[u8], times: FileTimes) -> io::Result<()> {
    if times.accessed {
        return Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS cannot set file access time"));
    }
    let Some(modified) = times.modified else {
        return Ok(());
    };
    let date = modified
        .to_date()
        .ok_or(io::const_error!(io::ErrorKind::InvalidInput, "time is before the AmigaOS epoch"))?;
    // SAFETY: `name` is NUL-terminated and `date` is a valid DateStamp.
    check(unsafe { sys::set_file_date(addr(name.as_ptr()), addr(&raw const date)) })
}

impl fmt::Debug for File {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("File").field("handle", &self.handle.0).finish()
    }
}

#[derive(Debug)]
pub struct DirBuilder {}

impl DirBuilder {
    pub fn new() -> DirBuilder {
        DirBuilder {}
    }

    pub fn mkdir(&self, path: &Path) -> io::Result<()> {
        let name = native_path(path)?;
        // SAFETY: `name` is valid, and the returned lock is released here.
        unsafe {
            let lock = sys::create_dir(addr(name.as_ptr()));
            if lock == 0 {
                return Err(io::Error::last_os_error());
            }
            sys::unlock(lock);
        }
        Ok(())
    }
}

fn lock_path(path: &Path) -> io::Result<u32> {
    let name = native_path(path)?;
    // SAFETY: `name` is a valid NUL-terminated string.
    let lock = unsafe { sys::lock(addr(name.as_ptr()), SHARED_LOCK) };
    if lock == 0 { Err(io::Error::last_os_error()) } else { Ok(lock) }
}

pub fn readdir(path: &Path) -> io::Result<ReadDir> {
    let lock = lock_path(path)?;
    let mut info = Box::new(FileInfoBlock::new());
    // SAFETY: the lock is held and `info` is longword aligned.
    if unsafe { sys::examine(lock, addr(&raw mut *info)) } == 0 {
        let error = io::Error::last_os_error();
        unsafe { sys::unlock(lock) };
        return Err(error);
    }
    let directory = ReadDir { lock, info, root: path.to_path_buf(), finished: false };
    if !FileAttr::from(&*directory.info).file_type.directory {
        return Err(io::const_error!(io::ErrorKind::NotADirectory, "not a directory"));
    }
    Ok(directory)
}

pub fn unlink(path: &Path) -> io::Result<()> {
    if lstat(path)?.file_type.directory {
        return Err(io::const_error!(io::ErrorKind::IsADirectory, "is a directory"));
    }
    let name = native_path(path)?;
    // SAFETY: `name` is a valid NUL-terminated string.
    check(unsafe { sys::delete_file(addr(name.as_ptr())) })
}

pub fn rename(old: &Path, new: &Path) -> io::Result<()> {
    let from = native_path(old)?;
    let to = native_path(new)?;
    // SAFETY: both names are valid NUL-terminated strings.
    unsafe {
        if sys::rename(addr(from.as_ptr()), addr(to.as_ptr())) != 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_OBJECT_EXISTS as i32) || stat(new)?.file_type.directory {
            return Err(error);
        }
        Err(io::Error::new(io::ErrorKind::Unsupported, "AmigaDOS cannot atomically replace an existing file"))
    }
}

pub fn rename_noreplace(old: &Path, new: &Path) -> io::Result<()> {
    let from = native_path(old)?;
    let to = native_path(new)?;
    // SAFETY: both names are valid. AmigaDOS refuses to overwrite the target.
    check(unsafe { sys::rename(addr(from.as_ptr()), addr(to.as_ptr())) })
}

pub fn copy(from: &Path, to: &Path) -> io::Result<u64> {
    let mut reader = fs::File::open(from)?;
    let metadata = reader.metadata()?;
    if !metadata.is_file() {
        return Err(crate::sys::fs::common::NOT_FILE_ERROR);
    }
    let mut writer = fs::File::create(to)?;
    let copied = io::copy(&mut reader, &mut writer)?;
    drop(writer);
    fs::set_permissions(to, metadata.permissions())?;
    Ok(copied)
}

pub fn set_perm(path: &Path, permissions: FilePermissions) -> io::Result<()> {
    let name = native_path(path)?;
    // SAFETY: `name` is a valid NUL-terminated string.
    check(unsafe { sys::set_protection(addr(name.as_ptr()), permissions.protection) })
}

pub fn set_perm_nofollow(path: &Path, permissions: FilePermissions) -> io::Result<()> {
    if lstat(path)?.file_type.soft_link {
        Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS cannot set symlink permissions without following it"))
    } else {
        set_perm(path, permissions)
    }
}

pub fn set_times(path: &Path, times: FileTimes) -> io::Result<()> {
    set_native_times(&native_path(path)?, times)
}

pub fn set_times_nofollow(path: &Path, times: FileTimes) -> io::Result<()> {
    if lstat(path)?.file_type.soft_link {
        Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS cannot set symlink times without following it"))
    } else {
        set_times(path, times)
    }
}

pub fn rmdir(path: &Path) -> io::Result<()> {
    if !lstat(path)?.file_type.directory {
        return Err(io::const_error!(io::ErrorKind::NotADirectory, "not a directory"));
    }
    let name = native_path(path)?;
    // SAFETY: `name` is a valid NUL-terminated string.
    check(unsafe { sys::delete_file(addr(name.as_ptr())) })
}

pub fn readlink(path: &Path) -> io::Result<PathBuf> {
    if !lstat(path)?.file_type.soft_link {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let parent = path.parent().unwrap_or(Path::new("."));
    let name = to_native(path.file_name().ok_or(io::ErrorKind::InvalidInput)?)?;
    let lock = lock_path(parent)?;
    let port = unsafe {
        crate::ptr::with_exposed_provenance::<u32>(((lock as usize) << 2) + 12).read()
    };
    if port == 0 {
        unsafe { sys::unlock(lock) };
        return Err(io::const_error!(io::ErrorKind::Unsupported, "filesystem does not support ReadLink"));
    }
    let target = read_system_name(|buffer, length| unsafe {
        sys::read_link(port, lock, addr(name.as_ptr()), buffer, length)
    });
    unsafe { sys::unlock(lock) };
    target.map(PathBuf::from)
}

pub fn symlink(original: &Path, link: &Path) -> io::Result<()> {
    let target = native_path(original)?;
    let name = native_path(link)?;
    // SAFETY: both names are valid NUL-terminated strings for MakeLink.
    check(unsafe { sys::make_link(addr(name.as_ptr()), addr(target.as_ptr()), 1) })
}

pub fn link(source: &Path, destination: &Path) -> io::Result<()> {
    let name = native_path(destination)?;
    let lock = lock_path(source)?;
    // SAFETY: the source lock and destination name remain valid for MakeLink.
    let result = check(unsafe { sys::make_link(addr(name.as_ptr()), lock, 0) });
    unsafe { sys::unlock(lock) };
    result
}

pub fn stat(path: &Path) -> io::Result<FileAttr> {
    let lock = lock_path(path)?;
    let mut info = FileInfoBlock::new();
    // SAFETY: the lock is held and `info` is longword aligned.
    let result = check(unsafe { sys::examine(lock, addr(&raw mut info)) }).map(|()| FileAttr::from(&info));
    unsafe { sys::unlock(lock) };
    result
}

pub fn lstat(path: &Path) -> io::Result<FileAttr> {
    let Some(name) = path.file_name() else { return stat(path) };
    let parent = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    for entry in readdir(parent)? {
        let entry = entry?;
        if entry.file_name().as_encoded_bytes().eq_ignore_ascii_case(name.as_encoded_bytes()) {
            return Ok(entry.attr);
        }
    }
    stat(path)
}

pub fn canonicalize(path: &Path) -> io::Result<PathBuf> {
    let lock = lock_path(path)?;
    // SAFETY: the lock is live for the closure and released once afterward.
    let name = read_system_name(|buffer, length| unsafe { sys::name_from_lock(lock, buffer, length) });
    unsafe { sys::unlock(lock) };
    name.map(PathBuf::from)
}
