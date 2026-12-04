use crate::ffi::{OsStr, OsString};
use crate::{fmt, io};
use crate::path::{Path, PathBuf};
use crate::sync::OnceLock;
use crate::sys::pal::syscall::{self as sys, addr};
use crate::sys::pal::{SHARED_LOCK, native_path, read_system_name, remember_directory};

pub fn getcwd() -> io::Result<PathBuf> {
    if !crate::sys::thread::is_dos_process() {
        return Err(io::const_error!(io::ErrorKind::Unsupported, "current directory requires a DOS process"));
    }
    // SAFETY: the empty string is valid and names the current directory.
    let lock = unsafe { sys::lock(addr(c"".as_ptr()), SHARED_LOCK) };
    if lock == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `lock` is live for the closure and released once afterward.
    let name = read_system_name(|buffer, length| unsafe { sys::name_from_lock(lock, buffer, length) });
    unsafe { sys::unlock(lock) };
    name.map(PathBuf::from)
}

pub fn chdir(path: &Path) -> io::Result<()> {
    if !crate::sys::thread::is_dos_process() {
        return Err(io::const_error!(io::ErrorKind::Unsupported, "current directory requires a DOS process"));
    }
    let name = native_path(path)?;
    // SAFETY: `name` is valid, and ownership of the old lock is transferred.
    unsafe {
        let lock = sys::lock(addr(name.as_ptr()), SHARED_LOCK);
        if lock == 0 {
            return Err(io::Error::last_os_error());
        }
        remember_directory(sys::current_dir(lock));
    }
    Ok(())
}

static MAIN_EXE: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn init_current_exe() {
    // Worker DOS processes do not inherit the launching process's program directory.
    if MAIN_EXE.get().is_some() {
        return;
    }
    if let Ok(path) = current_exe_for_process() {
        let _ = MAIN_EXE.set(path);
    }
}

pub fn current_exe() -> io::Result<PathBuf> {
    MAIN_EXE.get().cloned().map(Ok).unwrap_or_else(current_exe_for_process)
}

fn current_exe_for_process() -> io::Result<PathBuf> {
    if !crate::sys::thread::is_dos_process() {
        return Err(io::const_error!(io::ErrorKind::NotFound, "no current executable for bare Exec task"));
    }
    let name = crate::sys::args::args().next().ok_or(io::ErrorKind::NotFound)?;
    let dir = unsafe { sys::get_program_dir() };
    if dir == 0 {
        let bytes = name.as_encoded_bytes();
        return if bytes.contains(&b':') && !bytes.contains(&0) {
            Ok(PathBuf::from(name))
        } else {
            Err(io::ErrorKind::NotFound.into())
        };
    }
    let mut path = read_system_name(|buffer, length| unsafe {
        sys::name_from_lock(dir, buffer, length)
    })
    .map(PathBuf::from)?;
    let name = name.to_string_lossy();
    let name = name.rsplit([':', '/']).next().filter(|name| !name.is_empty())
        .ok_or(io::ErrorKind::NotFound)?;
    path.push(name);
    Ok(path)
}

pub fn temp_dir() -> PathBuf {
    if !crate::sys::thread::is_dos_process() {
        return PathBuf::from("RAM:");
    }
    const LDF_READ: u32 = 1;
    const LDF_VOLUMES: u32 = 8;
    const LDF_ASSIGNS: u32 = 16;
    let flags = LDF_READ | LDF_VOLUMES | LDF_ASSIGNS;
    let list = unsafe { sys::lock_dos_list(flags) };
    let present = if list != 0 {
        let name = addr(c"T".as_ptr());
        let found = unsafe {
            sys::find_dos_entry(list, name, LDF_ASSIGNS) != 0
                || sys::find_dos_entry(list, name, LDF_VOLUMES) != 0
        };
        unsafe { sys::unlock_dos_list(flags) };
        found
    } else {
        false
    };
    // Probe metadata only after DOS knows T:; a missing volume can request media.
    if present && crate::sys::env::without_requesters(|| crate::fs::metadata("T:").is_ok_and(|meta| meta.is_dir())) {
        PathBuf::from("T:")
    } else {
        PathBuf::from("RAM:")
    }
}

pub fn home_dir() -> Option<PathBuf> {
    crate::env::var_os("HOME").filter(|home| !home.is_empty()).map(PathBuf::from)
}

pub type SplitPaths<'a> = crate::iter::Map<
    crate::slice::Split<'a, u8, fn(&u8) -> bool>,
    fn(&[u8]) -> PathBuf,
>;

pub struct SplitPathsRef<'a>(crate::slice::Split<'a, u8, fn(&u8) -> bool>);

impl<'a> Iterator for SplitPathsRef<'a> {
    type Item = &'a Path;

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(path_ref_from_bytes)
    }
}

fn is_path_separator(byte: &u8) -> bool {
    *byte == b';'
}

fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    PathBuf::from(unsafe { OsStr::from_encoded_bytes_unchecked(bytes) })
}

fn path_ref_from_bytes(bytes: &[u8]) -> &Path {
    Path::new(unsafe { OsStr::from_encoded_bytes_unchecked(bytes) })
}

pub fn split_paths(unparsed: &OsStr) -> SplitPaths<'_> {
    unparsed.as_encoded_bytes().split(is_path_separator as fn(&u8) -> bool)
        .map(path_from_bytes as fn(&[u8]) -> PathBuf)
}

pub fn split_paths_ref(unparsed: &OsStr) -> Option<SplitPathsRef<'_>> {
    Some(SplitPathsRef(
        unparsed.as_encoded_bytes().split(is_path_separator as fn(&u8) -> bool),
    ))
}

#[derive(Debug)]
pub struct JoinPathsError;

pub fn join_paths<I, T>(paths: I) -> Result<OsString, JoinPathsError>
where
    I: Iterator<Item = T>,
    T: AsRef<OsStr>,
{
    let mut joined = Vec::new();
    for (index, path) in paths.enumerate() {
        let bytes = path.as_ref().as_encoded_bytes();
        if bytes.contains(&b';') {
            return Err(JoinPathsError);
        }
        if index != 0 {
            joined.push(b';');
        }
        joined.extend_from_slice(bytes);
    }
    Ok(unsafe { OsString::from_encoded_bytes_unchecked(joined) })
}

impl fmt::Display for JoinPathsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        "path segment contains separator `;`".fmt(f)
    }
}

impl crate::error::Error for JoinPathsError {}
