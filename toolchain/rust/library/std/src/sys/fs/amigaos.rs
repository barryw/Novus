use crate::borrow::Cow;
use crate::ffi::OsString;
use crate::fmt;
use crate::fs::{self, TryLockError};
use crate::io::{self, BorrowedCursor, IoSlice, IoSliceMut, SeekFrom};
use crate::path::{Component, Path, PathBuf};
use crate::sync::{Arc, Mutex, MutexGuard};
pub use crate::sys::fs::common::{ExtraHomeDirs, ExtraMediaDirs, exists};
use crate::sys::pal::held::{Held, Lock, acquired};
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
const ERROR_IS_SOFT_LINK: i32 = 233;
// Protection bits are active-low: a set bit denies the operation.
const FIBF_WRITE: u32 = 1 << 2;
const RECORD_LENGTH: u32 = i32::MAX as u32;
const REC_EXCLUSIVE: u32 = 0;
const REC_EXCLUSIVE_IMMED: u32 = 1;
const REC_SHARED: u32 = 2;
const REC_SHARED_IMMED: u32 = 3;
const ERROR_LOCK_COLLISION: i32 = 241;
const ERROR_LOCK_TIMEOUT: i32 = 242;
const ERROR_OBJECT_IN_USE: i32 = 202;
const ACTION_FLUSH: u32 = 27;
const ERROR_DELETE_PROTECTED: i32 = 222;
const EXCLUSIVE_LOCK: u32 = -1i32 as u32;
const LOCK_SAME: u32 = 0;

const FILE_TOO_LARGE: io::Error =
    io::const_error!(io::ErrorKind::InvalidInput, "AmigaDOS file offsets are limited to 2 GiB");

fn check(succeeded: u32) -> io::Result<()> {
    if succeeded != 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

fn unresolved_link(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(ERROR_IS_SOFT_LINK)
}

fn resolved_parent_path(path: &Path) -> io::Result<Vec<u8>> {
    let raw = native_path(path)?;
    // Some handlers fail to follow a soft link inside a path.
    for parent in path.ancestors().skip(1) {
        if parent.as_os_str().is_empty() {
            break;
        }
        let name = native_path(parent)?;
        let Ok(lock) = Lock::new(|| acquired(unsafe { sys::lock(addr(name.as_ptr()), SHARED_LOCK) })) else {
            continue;
        };
        let canonical = read_system_name(|buffer, length| unsafe {
            sys::name_from_lock(lock.raw(), buffer, length)
        });
        drop(lock);
        let canonical = canonical?;
        let Ok(suffix) = path.strip_prefix(parent) else { continue };
        return native_path(&PathBuf::from(canonical).join(suffix));
    }
    Ok(raw)
}

// `dyn`, not generic: one copy of the soft-link resolution serves every caller.
fn call_path(path: &Path, follow_final_link: bool, call: &mut dyn FnMut(u32) -> u32) -> io::Result<u32> {
    if !crate::sys::thread::is_dos_process() {
        return Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS file operations require a DOS process"));
    }
    let mut path = Cow::Borrowed(path);
    for _ in 0..15 {
        let name = native_path(&path)?;
        let result = call(addr(name.as_ptr()));
        if result != 0 {
            return Ok(result);
        }
        let mut error = io::Error::last_os_error();
        if !unresolved_link(&error) {
            return Err(error);
        }
        let resolved = resolved_parent_path(&path)?;
        if resolved != name {
            let result = call(addr(resolved.as_ptr()));
            if result != 0 {
                return Ok(result);
            }
            error = io::Error::last_os_error();
            if !unresolved_link(&error) {
                return Err(error);
            }
        }
        let mut redirected = None;
        for prefix in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
            if !follow_final_link && prefix == path.as_ref() {
                break;
            }
            let Some(name) = prefix.file_name() else {
                continue;
            };
            let parent = prefix.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
            let mut found = false;
            for entry in readdir(parent)? {
                let entry = entry?;
                if !entry.file_name().as_encoded_bytes().eq_ignore_ascii_case(name.as_encoded_bytes()) {
                    continue;
                }
                found = true;
                if entry.attr.file_type.soft_link {
                    let target = readlink(prefix)?;
                    let target_path = if target.is_absolute() {
                        target
                    } else {
                        let mut target_path = parent.to_path_buf();
                        for component in target.components() {
                            match component {
                                Component::ParentDir => { target_path.pop(); }
                                Component::CurDir => {}
                                _ => target_path.push(component),
                            }
                        }
                        target_path
                    };
                    // `prefix` is one of `path`'s ancestors, so this always strips.
                    let Ok(suffix) = path.strip_prefix(prefix) else { break };
                    redirected = Some(if suffix.as_os_str().is_empty() { target_path } else { target_path.join(suffix) });
                }
                break;
            }
            if !found || redirected.is_some() {
                break;
            }
        }
        if let Some(next) = redirected {
            path = Cow::Owned(next);
        } else {
            return Err(error);
        }
    }
    Err(io::const_error!(io::ErrorKind::FilesystemLoop, "too many AmigaDOS soft links"))
}

fn name_of(info: &FileInfoBlock) -> OsString {
    let end = info.file_name.iter().position(|&byte| byte == 0).unwrap_or(info.file_name.len());
    from_native(&info.file_name[..end])
}

pub struct File {
    handle: Arc<Handle>,
    readable: bool,
    writable: bool,
    // Each write first moves to the end of the file.
    append: bool,
}

/// The open handle, the cursor past the end of the file, and the handle's
/// listing, which closes it if the program ends without the last File.
struct Handle(u32, Mutex<Option<u64>>, Held);

impl Handle {
    /// Opens a handle with `open` into state made before it, where it is
    /// listed as soon as it exists.
    fn open(open: impl FnOnce() -> io::Result<u32>) -> io::Result<Arc<Handle>> {
        let mut state = Arc::new(Handle(0, Mutex::new(None), Held::new()));
        let handle = Arc::get_mut(&mut state).unwrap();
        handle.0 = open()?;
        // SAFETY: the Arc's contents stay where they are until it is dropped.
        unsafe { handle.2.list(handle.0, crate::sys::pal::held::close) };
        Ok(state)
    }

    fn cursor(&self) -> MutexGuard<'_, Option<u64>> {
        self.1.lock().unwrap_or_else(|poison| poison.into_inner())
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // The last File owner closes the handle once.
        self.2.release();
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
    lock: Lock,
    info: Box<FileInfoBlock>,
    root: PathBuf,
    finished: bool,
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
        let advanced = unsafe { sys::ex_next(self.lock.raw(), addr(&raw mut *self.info)) } != 0;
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

    // Inlined, so that where the options are constants, as in `File::open`,
    // `File::create` and `fs::read`, a program does not carry the exclusive
    // creation that `create_new` needs.
    #[inline(always)]
    pub fn open(path: &Path, options: &OpenOptions) -> io::Result<File> {
        if options.create_new { File::open_new(path, options) } else { File::open_named(path, options) }
    }

    /// Checks `options`; true if they ask for write access.
    fn writable(options: &OpenOptions) -> io::Result<bool> {
        let writable = options.write || options.append;
        if (options.truncate || options.create || options.create_new) && !writable {
            return Err(io::const_error!(io::ErrorKind::InvalidInput, "creating or truncating a file requires write or append access"));
        }
        if options.truncate && options.append && !options.create_new {
            return Err(io::const_error!(io::ErrorKind::InvalidInput, "append and truncate cannot both be enabled"));
        }
        if !options.read && !writable {
            return Err(io::const_error!(io::ErrorKind::InvalidInput, "must specify at least one of read, write, or append access"));
        }
        if !crate::sys::thread::is_dos_process() {
            return Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS file operations require a DOS process"));
        }
        Ok(writable)
    }

    fn open_new(path: &Path, options: &OpenOptions) -> io::Result<File> {
        let writable = File::writable(options)?;
        let name = native_path(path)?;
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
        Ok(File { handle: Handle::open(|| create_exclusive(path))?, readable: options.read, writable, append: options.append })
    }

    fn open_named(path: &Path, options: &OpenOptions) -> io::Result<File> {
        let writable = File::writable(options)?;
        let mode = if options.create && options.truncate {
            MODE_NEWFILE
        } else if options.create {
            MODE_READWRITE
        } else {
            MODE_OLDFILE
        };
        // SAFETY: call_path passes a valid NUL-terminated name.
        let handle = Handle::open(|| call_path(path, true, &mut |name| unsafe { sys::open(name, mode) }))?;

        let file = File { handle, readable: options.read, writable, append: options.append };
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
        self.flush()?;
        // SAFETY: the handle is open; `fh_Type` is its handler port, or null for NIL:.
        let port = unsafe { crate::ptr::with_exposed_provenance::<u32>(((self.handle.0 as usize) << 2) + 8).read() };
        if port == 0 {
            return Ok(());
        }
        // The handler replies once its buffers reach the device. A handler
        // without this packet fails with ERROR_ACTION_NOT_KNOWN (`Unsupported`).
        // SAFETY: the port belongs to the handler of this open file.
        check(unsafe { sys::do_pkt(port, ACTION_FLUSH, 0, 0, 0, 0, 0) })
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

    fn seek_raw(&self, position: u64) -> io::Result<()> {
        let position = i32::try_from(position).map_err(|_| FILE_TOO_LARGE)?;
        // SAFETY: the handle is open and position is representable by AmigaDOS.
        if unsafe { sys::seek(self.handle.0, position as u32, OFFSET_BEGINNING as u32) } as i32 == -1 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn tell_raw(&self) -> io::Result<u64> {
        // SAFETY: a zero relative seek reports the current DOS position.
        let position = unsafe { sys::seek(self.handle.0, 0, OFFSET_CURRENT as u32) } as i32;
        if position < 0 { Err(io::Error::last_os_error()) } else { Ok(position as u64) }
    }

    fn write_zeros(&self, start: u64, end: u64) -> io::Result<()> {
        self.seek_raw(start)?;
        let zeros = [0u8; 4096];
        let mut remaining = end - start;
        while remaining != 0 {
            let length = remaining.min(zeros.len() as u64) as u32;
            // SAFETY: `zeros` contains `length` initialized bytes.
            let count = unsafe { sys::write(self.handle.0, addr(zeros.as_ptr()), length) } as i32;
            if count < 0 {
                return Err(io::Error::last_os_error());
            }
            if count == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            if count as u32 > length {
                return Err(io::const_error!(io::ErrorKind::InvalidData, "AmigaDOS write exceeded buffer"));
            }
            remaining -= count as u64;
        }
        Ok(())
    }

    fn materialize_read_cursor(&self, cursor: &mut Option<u64>) -> io::Result<bool> {
        if let Some(position) = *cursor {
            if position >= self.file_attr()?.size {
                return Ok(false);
            }
            self.seek_raw(position)?;
            *cursor = None;
        }
        Ok(true)
    }

    pub fn truncate(&self, size: u64) -> io::Result<()> {
        let size = i32::try_from(size).map_err(|_| FILE_TOO_LARGE)? as u64;
        if !self.writable {
            return Err(io::const_error!(io::ErrorKind::PermissionDenied, "file is not open for writing"));
        }
        let mut cursor = self.handle.cursor();
        let position = match *cursor { Some(position) => position, None => self.tell_raw()? };
        let old_size = self.file_attr()?.size;
        let result = if size > old_size {
            self.write_zeros(old_size, size)
        } else if size < old_size {
            // SAFETY: the handle is open. DOS may move its cursor to the new EOF.
            let new_size = unsafe { sys::set_file_size(self.handle.0, size as u32, OFFSET_BEGINNING as u32) } as i32;
            if new_size < 0 {
                Err(io::Error::last_os_error())
            } else if new_size as u64 != size {
                Err(io::const_error!(io::ErrorKind::InvalidData, "AmigaDOS did not set requested file size"))
            } else {
                Ok(())
            }
        } else {
            Ok(())
        };
        if let Err(error) = result {
            *cursor = Some(position);
            return Err(error);
        }
        if position > size {
            *cursor = Some(position);
            Ok(())
        } else {
            self.seek_raw(position)?;
            *cursor = None;
            Ok(())
        }
    }

    pub fn read(&self, buffer: &mut [u8]) -> io::Result<usize> {
        if !self.readable {
            return Err(io::const_error!(io::ErrorKind::PermissionDenied, "file is not open for reading"));
        }
        let mut cursor = self.handle.cursor();
        if buffer.is_empty() || !self.materialize_read_cursor(&mut cursor)? {
            return Ok(0);
        }
        let length = buffer.len().min(i32::MAX as usize) as u32;
        // SAFETY: the handle is open and the buffer is writable for `length`.
        let count = unsafe { sys::read(self.handle.0, addr(buffer.as_mut_ptr()), length) } as i32;
        crate::sys::thread::check_break();
        if count < 0 {
            Err(io::Error::last_os_error())
        } else if count as u32 > length {
            Err(io::const_error!(io::ErrorKind::InvalidData, "AmigaDOS read exceeded buffer"))
        } else {
            Ok(count as usize)
        }
    }

    pub fn read_vectored(&self, buffers: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        crate::io::default_read_vectored(|buffer| self.read(buffer), buffers)
    }

    pub fn is_read_vectored(&self) -> bool {
        false
    }

    pub fn read_buf(&self, mut cursor: BorrowedCursor<'_, u8>) -> io::Result<()> {
        if !self.readable {
            return Err(io::const_error!(io::ErrorKind::PermissionDenied, "file is not open for reading"));
        }
        let mut position = self.handle.cursor();
        if !self.materialize_read_cursor(&mut position)? {
            return Ok(());
        }
        let length = cursor.capacity().min(i32::MAX as usize) as u32;
        if length == 0 {
            return Ok(());
        }
        // SAFETY: DOS writes at most `length` bytes into the unfilled cursor region.
        let count = unsafe {
            sys::read(self.handle.0, addr(cursor.as_mut().as_mut_ptr().cast::<u8>()), length)
        } as i32;
        if count < 0 {
            return Err(io::Error::last_os_error());
        }
        if count as u32 > length {
            return Err(io::const_error!(io::ErrorKind::InvalidData, "AmigaDOS read exceeded buffer"));
        }
        // SAFETY: `count` bytes were initialized by the successful DOS read.
        unsafe { cursor.advance(count as usize) };
        Ok(())
    }

    pub fn write(&self, buffer: &[u8]) -> io::Result<usize> {
        if !self.writable {
            return Err(io::const_error!(io::ErrorKind::PermissionDenied, "file is not open for writing"));
        }
        let mut cursor = self.handle.cursor();
        if buffer.is_empty() {
            return Ok(0);
        }
        if self.append {
            // AmigaDOS has no append mode. The cursor lock makes this seek and
            // the write one step for every clone of this handle; a separately
            // opened handle or another process can still write in between.
            // SAFETY: the handle is open.
            if unsafe { sys::seek(self.handle.0, 0, OFFSET_END as u32) } as i32 == -1 {
                return Err(io::Error::last_os_error());
            }
            *cursor = None;
        } else if let Some(position) = *cursor {
            let size = self.file_attr()?.size;
            if position > size {
                self.write_zeros(size, position)?;
            } else {
                self.seek_raw(position)?;
            }
            *cursor = None;
        }
        let length = buffer.len().min(i32::MAX as usize) as u32;
        // SAFETY: the handle is open and the buffer is readable for `length`.
        let count = unsafe { sys::write(self.handle.0, addr(buffer.as_ptr()), length) } as i32;
        crate::sys::thread::check_break();
        if count < 0 {
            Err(io::Error::last_os_error())
        } else if count as u32 > length {
            Err(io::const_error!(io::ErrorKind::InvalidData, "AmigaDOS write exceeded buffer"))
        } else {
            Ok(count as usize)
        }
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
        let mut cursor = self.handle.cursor();
        let size = self.file_attr()?.size;
        let current = match *cursor { Some(position) => position, None => self.tell_raw()? };
        let next = match position {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::End(offset) => size.checked_add_signed(offset),
            SeekFrom::Current(offset) => current.checked_add_signed(offset),
        };
        let next = next.ok_or(io::const_error!(io::ErrorKind::InvalidInput, "invalid file seek"))?;
        if next > i32::MAX as u64 {
            return Err(FILE_TOO_LARGE);
        }
        if next > size {
            *cursor = Some(next);
        } else {
            self.seek_raw(next)?;
            *cursor = None;
        }
        Ok(next)
    }

    pub fn size(&self) -> Option<io::Result<u64>> {
        Some(self.file_attr().map(|attr| attr.size))
    }

    pub fn tell(&self) -> io::Result<u64> {
        let cursor = self.handle.cursor();
        match *cursor { Some(position) => Ok(position), None => self.tell_raw() }
    }

    pub fn duplicate(&self) -> io::Result<File> {
        Ok(File {
            handle: Arc::clone(&self.handle),
            readable: self.readable,
            writable: self.writable,
            append: self.append,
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

static NEXT_TEMPORARY: crate::sync::atomic::AtomicU32 = crate::sync::atomic::AtomicU32::new(0);

/// A name unique to this task and call, for a short-lived sibling file.
fn temporary_name(extension: &str) -> String {
    // SAFETY: FindTask(NULL) returns the running task.
    let task = unsafe { sys::find_task(0) };
    let serial = NEXT_TEMPORARY.fetch_add(1, crate::sync::atomic::Ordering::Relaxed);
    // 22 characters: within the 30-character limit of older filesystems.
    format!("rs{task:08x}{serial:08x}.{extension}")
}

/// Creates `path` only if nothing has that name, and opens it.
///
/// `Open` cannot refuse an existing name, but `Rename` can, and a handler
/// processes each rename as one packet. An empty file is therefore created
/// under a temporary name in the same directory and renamed into place.
fn create_exclusive(path: &Path) -> io::Result<u32> {
    let target = rename_path(path)?;
    let parent = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let parent = canonicalize(parent)?;
    let mut attempts = 0;
    let temporary = loop {
        let temporary = native_path(&parent.join(temporary_name("new")))?;
        // SAFETY: `temporary` is a valid NUL-terminated string.
        let handle = unsafe { sys::open(addr(temporary.as_ptr()), MODE_NEWFILE) };
        if handle != 0 {
            // SAFETY: the handle was just opened.
            unsafe { sys::close(handle) };
            break temporary;
        }
        let error = io::Error::last_os_error();
        attempts += 1;
        // Another holder of a stale temporary name: try the next name.
        if error.raw_os_error() != Some(ERROR_OBJECT_IN_USE) || attempts == 8 {
            return Err(error);
        }
    };
    // SAFETY: both names are valid. AmigaDOS refuses to overwrite the target.
    unsafe {
        if sys::rename(addr(temporary.as_ptr()), addr(target.as_ptr())) == 0 {
            let error = io::Error::last_os_error();
            sys::delete_file(addr(temporary.as_ptr()));
            return Err(error);
        }
        let handle = sys::open(addr(target.as_ptr()), MODE_OLDFILE);
        if handle == 0 { Err(io::Error::last_os_error()) } else { Ok(handle) }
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
        // AmigaDOS rejects CreateDir("") although "." names the existing current directory.
        if !path.as_os_str().is_empty()
            && path.components().all(|component| component == Component::CurDir)
        {
            drop(lock_path(path)?);
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        // SAFETY: call_path passes a valid name, and the returned lock is released here.
        let lock = call_path(path, false, &mut |name| unsafe { sys::create_dir(name) })?;
        unsafe { sys::unlock(lock) };
        Ok(())
    }
}

/// A shared lock on `path`, for a call that ends before anything can end
/// the program.
fn locked(path: &Path) -> io::Result<u32> {
    // SAFETY: call_path passes a valid NUL-terminated name.
    call_path(path, true, &mut |name| unsafe { sys::lock(name, SHARED_LOCK) })
}

fn lock_path(path: &Path) -> io::Result<Lock> {
    Lock::new(|| locked(path))
}

pub struct Dir {
    lock: Lock,
}

impl Dir {
    pub fn open(path: &Path, options: &OpenOptions) -> io::Result<Self> {
        if options.append || options.truncate || options.create || options.create_new {
            return Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS cannot open a directory with file creation options"));
        }
        if options.write {
            return Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS directory locks have no writable open mode"));
        }
        if !options.read {
            return Err(io::const_error!(io::ErrorKind::InvalidInput, "directory open needs read access"));
        }
        let dir = Self { lock: lock_path(path)? };
        if !dir.self_metadata()?.file_type.directory {
            return Err(io::const_error!(io::ErrorKind::NotADirectory, "not a directory"));
        }
        Ok(dir)
    }

    pub fn open_for_traversal(path: &Path) -> io::Result<Self> {
        let mut options = OpenOptions::new();
        options.read(true);
        Self::open(path, &options)
    }

    pub fn duplicate(&self) -> io::Result<Self> {
        Ok(Self { lock: Lock::new(|| acquired(unsafe { sys::dup_lock(self.lock.raw()) }))? })
    }

    fn with_current<T>(&self, operation: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
        // A Dir sent to a bare Exec task cannot call DOS there.
        if !crate::sys::thread::is_dos_process() {
            return Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS file operations require a DOS process"));
        }
        let temporary = unsafe { sys::dup_lock(self.lock.raw()) };
        if temporary == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the caller is a DOS process, and the duplicate lock is this
        // call's, unlocked once it is no longer current.
        unsafe { crate::sys::pal::with_current_dir(temporary, true, operation) }
    }

    fn name(&self) -> io::Result<PathBuf> {
        read_system_name(|buffer, length| unsafe { sys::name_from_lock(self.lock.raw(), buffer, length) })
            .map(PathBuf::from)
    }

    pub fn self_metadata(&self) -> io::Result<FileAttr> {
        let mut info = FileInfoBlock::new();
        check(unsafe { sys::examine(self.lock.raw(), addr(&raw mut info)) })?;
        Ok(FileAttr::from(&info))
    }

    pub fn open_file(&self, path: &Path, options: &OpenOptions) -> io::Result<File> {
        self.with_current(|| File::open(path, options))
    }

    pub fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.with_current(|| fs::remove_file(path))
    }

    pub fn rename(&self, from: &Path, to_dir: &Self, to: &Path) -> io::Result<()> {
        let destination = to_dir.name()?.join(to);
        self.with_current(|| fs::rename(from, &destination))
    }

    pub fn create_dir(&self, path: &Path) -> io::Result<()> {
        self.with_current(|| fs::create_dir(path))
    }

    pub fn open_dir(&self, path: &Path, options: &OpenOptions) -> io::Result<Self> {
        self.with_current(|| Self::open(path, options))
    }

    pub fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.with_current(|| fs::remove_dir(path))
    }

    pub fn metadata(&self, path: &Path) -> io::Result<FileAttr> {
        self.with_current(|| stat(path))
    }

    pub fn symlink_metadata(&self, path: &Path) -> io::Result<FileAttr> {
        self.with_current(|| lstat(path))
    }
}

impl fmt::Debug for Dir {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dir").field("lock", &self.lock.raw()).finish()
    }
}

pub fn readdir(path: &Path) -> io::Result<ReadDir> {
    let lock = lock_path(path)?;
    let mut info = Box::new(FileInfoBlock::new());
    // SAFETY: the lock is held and `info` is longword aligned.
    check(unsafe { sys::examine(lock.raw(), addr(&raw mut *info)) })?;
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
    // SAFETY: call_path passes a valid NUL-terminated name.
    call_path(path, false, &mut |name| unsafe { sys::delete_file(name) }).map(|_| ())
}

pub fn rename(old: &Path, new: &Path) -> io::Result<()> {
    let from = rename_path(old)?;
    let to = rename_path(new)?;
    // SAFETY: both names are valid NUL-terminated strings.
    if unsafe { sys::rename(addr(from.as_ptr()), addr(to.as_ptr())) } != 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(ERROR_OBJECT_EXISTS as i32) {
        return Err(error);
    }
    let target = lstat(new)?.file_type;
    if target.directory {
        return Err(error);
    }
    if lstat(old)?.file_type.directory {
        return Err(io::const_error!(io::ErrorKind::NotADirectory, "cannot replace a file with a directory"));
    }
    replace_file(&from, &to, new, target.soft_link)
}

/// Replaces existing file `to` with `from`.
///
/// AmigaDOS `Rename` never overwrites, so this takes three renames/deletes and
/// is not atomic: the target name is briefly absent. Its old contents stay
/// under a backup name in the same directory until the new file is in place,
/// and are restored if that step fails.
fn replace_file(from: &[u8], to: &[u8], new: &Path, target_is_link: bool) -> io::Result<()> {
    // SAFETY: all names are valid NUL-terminated strings; each lock is released.
    unsafe {
        if !target_is_link {
            // Two names for one file: POSIX leaves both untouched.
            let source = sys::lock(addr(from.as_ptr()), SHARED_LOCK);
            let shared = sys::lock(addr(to.as_ptr()), SHARED_LOCK);
            let same = source != 0 && shared != 0 && sys::same_lock(source, shared) == LOCK_SAME;
            if source != 0 { sys::unlock(source); }
            if shared != 0 { sys::unlock(shared); }
            if same {
                return Ok(());
            }
            // The old file could not be deleted while something holds it open,
            // so refuse before changing anything.
            let target = sys::lock(addr(to.as_ptr()), EXCLUSIVE_LOCK);
            if target == 0 {
                return Err(io::Error::last_os_error());
            }
            sys::unlock(target);
        }
        let parent = new.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let backup = native_path(&canonicalize(parent)?.join(temporary_name("old")))?;
        check(sys::rename(addr(to.as_ptr()), addr(backup.as_ptr())))?;
        if sys::rename(addr(from.as_ptr()), addr(to.as_ptr())) == 0 {
            let error = io::Error::last_os_error();
            sys::rename(addr(backup.as_ptr()), addr(to.as_ptr()));
            return Err(error);
        }
        // The replacement succeeded; a backup that cannot be removed is left behind.
        if sys::delete_file(addr(backup.as_ptr())) == 0 && sys::io_err() as i32 == ERROR_DELETE_PROTECTED {
            sys::set_protection(addr(backup.as_ptr()), 0);
            sys::delete_file(addr(backup.as_ptr()));
        }
    }
    Ok(())
}

fn rename_path(path: &Path) -> io::Result<Vec<u8>> {
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let parent = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    native_path(&canonicalize(parent)?.join(name))
}

pub fn rename_noreplace(old: &Path, new: &Path) -> io::Result<()> {
    let from = rename_path(old)?;
    let to = rename_path(new)?;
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
    let target = if lstat(path)?.file_type.soft_link { Cow::Owned(canonicalize(path)?) } else { Cow::Borrowed(path) };
    // SAFETY: call_path passes a valid NUL-terminated name.
    call_path(&target, true, &mut |name| unsafe { sys::set_protection(name, permissions.protection) }).map(|_| ())
}

pub fn set_perm_nofollow(path: &Path, permissions: FilePermissions) -> io::Result<()> {
    if lstat(path)?.file_type.soft_link {
        Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS cannot set symlink permissions without following it"))
    } else {
        set_perm(path, permissions)
    }
}

pub fn set_times(path: &Path, times: FileTimes) -> io::Result<()> {
    let target = if lstat(path)?.file_type.soft_link { Cow::Owned(canonicalize(path)?) } else { Cow::Borrowed(path) };
    set_native_times(&native_path(&target)?, times)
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
    // SAFETY: call_path passes a valid NUL-terminated name.
    call_path(path, false, &mut |name| unsafe { sys::delete_file(name) }).map(|_| ())
}

pub fn remove_dir_all(path: &Path) -> io::Result<()> {
    if lstat(path)?.file_type.soft_link {
        return unlink(path);
    }
    // A plain file fails in `readdir` with "not a directory". The scan is finished and
    // its lock released before anything is deleted: the Kickstart 2.04 RAM disk refuses
    // to delete entries of a directory that is being scanned.
    let children: Vec<_> = readdir(path)?.collect();
    for child in children {
        let child = child?;
        let path = child.path();
        let result = if child.attr.file_type.directory { remove_dir_all(&path) } else { unlink(&path) };
        // Another thread may have removed the entry first.
        if let Err(error) = result
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error);
        }
    }
    match rmdir(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

pub fn readlink(path: &Path) -> io::Result<PathBuf> {
    if !lstat(path)?.file_type.soft_link {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let parent = path.parent().unwrap_or(Path::new("."));
    let name = to_native(path.file_name().ok_or(io::ErrorKind::InvalidInput)?)?;
    let lock = lock_path(parent)?;
    let port = unsafe {
        crate::ptr::with_exposed_provenance::<u32>(((lock.raw() as usize) << 2) + 12).read()
    };
    if port == 0 {
        return Err(io::const_error!(io::ErrorKind::Unsupported, "filesystem does not support ReadLink"));
    }
    read_system_name(|buffer, length| unsafe {
        sys::read_link(port, lock.raw(), addr(name.as_ptr()), buffer, length)
    })
    .map(PathBuf::from)
}

pub fn symlink(original: &Path, link: &Path) -> io::Result<()> {
    let target = if original.is_absolute() { native_path(original)? } else { to_native(original.as_os_str())? };
    // SAFETY: both names are valid NUL-terminated strings for MakeLink.
    call_path(link, false, &mut |name| unsafe { sys::make_link(name, addr(target.as_ptr()), 1) }).map(|_| ())
}

pub fn link(source: &Path, destination: &Path) -> io::Result<()> {
    if lstat(source)?.file_type.soft_link {
        return Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS cannot hard-link a soft link"));
    }
    let lock = lock_path(source)?;
    // SAFETY: the source lock and destination name remain valid for MakeLink.
    call_path(destination, false, &mut |name| unsafe { sys::make_link(name, lock.raw(), 0) }).map(|_| ())
}

pub fn stat(path: &Path) -> io::Result<FileAttr> {
    let lock = locked(path)?;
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
    // SAFETY: the lock is live for the closure.
    read_system_name(|buffer, length| unsafe { sys::name_from_lock(lock.raw(), buffer, length) }).map(PathBuf::from)
}
