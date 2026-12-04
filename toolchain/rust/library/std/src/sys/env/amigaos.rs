use crate::ffi::{CStr, OsStr, OsString};
use crate::ptr::{with_exposed_provenance, with_exposed_provenance_mut};
use crate::sys::pal::syscall::{self as sys, addr};
use crate::sys::pal::{ERROR_OBJECT_NOT_FOUND, from_native, to_native};
use crate::sync::Mutex;
use crate::{fmt, fs, io};

const LV_VAR: u32 = 0;
const GVF_GLOBAL_ONLY: u32 = 0x100;
const GVF_LOCAL_ONLY: u32 = 0x200;
const GVF_BINARY_VAR: u32 = 0x400;
const PROCESS_WINDOW_PTR: usize = 184;
const PROCESS_LOCAL_VARS: usize = 208;
const LOCAL_VAR_TYPE: usize = 8;
const LOCAL_VAR_NAME: usize = 10;
const NO_REQUESTERS: u32 = u32::MAX;

static CHANGES: Mutex<Vec<(OsString, Option<OsString>)>> = Mutex::new(Vec::new());

fn same_name(left: &OsStr, right: &OsStr) -> bool {
    left.as_encoded_bytes().eq_ignore_ascii_case(right.as_encoded_bytes())
}

pub(crate) fn native_var_name(name: &OsStr) -> io::Result<Vec<u8>> {
    let native = to_native(name)?;
    let bytes = &native[..native.len() - 1];
    if bytes.is_empty() || bytes.contains(&b'=') || bytes.windows(2).any(|pair| pair == b"//") {
        return Err(io::const_error!(io::ErrorKind::InvalidInput, "invalid AmigaDOS variable name (empty, '=' or '//')"));
    }
    Ok(native)
}

fn record_change(name: &OsStr, value: Option<&OsStr>) {
    let mut changes = CHANGES.lock().unwrap();
    changes.retain(|(key, _)| !same_name(key, name));
    changes.push((name.to_owned(), value.map(OsStr::to_owned)));
}

/// Snapshot of local process variables and global `ENV:` variables.
pub struct Env {
    values: crate::vec::IntoIter<(OsString, OsString)>,
}

impl fmt::Debug for Env {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_list().entries(self.values.as_slice()).finish()
    }
}

impl Iterator for Env {
    type Item = (OsString, OsString);

    fn next(&mut self) -> Option<(OsString, OsString)> {
        self.values.next()
    }
}

pub fn env() -> Env {
    let mut values = Vec::new();
    if !crate::sys::thread::is_dos_process() {
        values.extend(CHANGES.lock().unwrap().iter().filter_map(|(name, value)| {
            value.as_ref().map(|value| (name.clone(), value.clone()))
        }));
        return Env { values: values.into_iter() };
    }
    // SAFETY: the current DOS process owns this list. SetVar/DeleteVar are
    // unsafe with concurrent readers, and every live LocalVar has a name.
    unsafe {
        let process = sys::find_task(0) as usize;
        let tail = process + PROCESS_LOCAL_VARS + 4;
        let mut node = with_exposed_provenance::<u32>(process + PROCESS_LOCAL_VARS).read() as usize;
        while node != 0 && node != tail {
            let next = with_exposed_provenance::<u32>(node).read() as usize;
            if with_exposed_provenance::<u8>(node + LOCAL_VAR_TYPE).read() == LV_VAR as u8 {
                let name = with_exposed_provenance::<u32>(node + LOCAL_VAR_NAME).read() as usize;
                if name != 0 {
                    let name = CStr::from_ptr(with_exposed_provenance(name));
                    let name = from_native(name.to_bytes());
                    if let Some(value) = getenv(&name) {
                        values.push((name, value));
                    }
                }
            }
            node = next;
        }
    }

    for (name, value) in CHANGES.lock().unwrap().iter() {
        values.retain(|(key, _)| !same_name(key, name));
        if let Some(value) = value {
            values.push((name.clone(), value.clone()));
        }
    }

    // Global variables are files under ENV:. Apply local changes first so a
    // removed local variable reveals a same-named global variable.
    without_requesters(|| {
        let mut directories = vec![(crate::path::PathBuf::from("ENV:"), String::new())];
        while let Some((path, prefix)) = directories.pop() {
            let Ok(entries) = fs::read_dir(path) else { continue };
            let mut children = Vec::new();
            for entry in entries.flatten() {
                let component = entry.file_name();
                let name = format!("{}{}", prefix, component.to_string_lossy());
                children.push((entry.path(), name, entry.file_type().is_ok_and(|kind| kind.is_dir())));
            }
            for (path, name, is_dir) in children {
                if is_dir {
                    directories.push((path, format!("{name}/")));
                } else if !values.iter().any(|(key, _)| key.to_string_lossy().eq_ignore_ascii_case(&name)) {
                    if let Some(value) = getenv(OsStr::new(&name)) {
                        values.push((name.into(), value));
                    }
                }
            }
        }
    });
    Env { values: values.into_iter() }
}

/// A global lookup with no `ENV:` assign would otherwise block on a DOS requester.
pub(crate) fn without_requesters<T>(call: impl FnOnce() -> T) -> T {
    if !crate::sys::thread::is_dos_process() {
        return call();
    }
    // SAFETY: FindTask(NULL) returns this process, which contains pr_WindowPtr.
    unsafe {
        let process = sys::find_task(0) as usize;
        let window = with_exposed_provenance_mut::<u32>(process + PROCESS_WINDOW_PTR);
        let saved = window.read_volatile();
        window.write_volatile(NO_REQUESTERS);
        let result = call();
        window.write_volatile(saved);
        result
    }
}

pub fn getenv(name: &OsStr) -> Option<OsString> {
    let changed = CHANGES.lock().unwrap().iter().find(|(key, _)| same_name(key, name))
        .map(|(_, value)| value.clone());
    match changed {
        Some(Some(value)) => return Some(value),
        Some(None) => return getvar(name, GVF_GLOBAL_ONLY | GVF_BINARY_VAR),
        None => {}
    }
    getvar(name, GVF_BINARY_VAR)
}

fn getvar(name: &OsStr, flags: u32) -> Option<OsString> {
    if !crate::sys::thread::is_dos_process() {
        return None;
    }
    let name = native_var_name(name).ok()?;
    let mut buffer = vec![0u8; 256];
    loop {
        // SAFETY: both buffers are valid and the size is passed to the OS.
        let length = without_requesters(|| unsafe {
            sys::get_var(addr(name.as_ptr()), addr(buffer.as_mut_ptr()), buffer.len() as u32, flags)
        }) as i32;
        if length < 0 {
            return None;
        }
        let length = length as usize;
        // V36 returns the full length; V37+ returns copied length and puts
        // the full length in IoErr. Never slice with V36's uncopied length.
        let needed = if sys::dos_version() < 37 {
            length
        } else {
            usize::try_from(unsafe { sys::io_err() } as i32).ok()?
        };
        if needed < buffer.len() {
            return Some(from_native(&buffer[..length.min(needed)]));
        }
        let size = needed.checked_add(1).filter(|&size| size <= i32::MAX as usize)?;
        buffer.try_reserve_exact(size - buffer.len()).ok()?;
        buffer.resize(size, 0);
    }
}

pub unsafe fn setenv(name: &OsStr, value: &OsStr) -> io::Result<()> {
    if !crate::sys::thread::is_dos_process() {
        return Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS variables require a DOS process"));
    }
    let native_name = native_var_name(name)?;
    let native_value = to_native(value)?;
    // SAFETY: both strings are valid. The value length excludes its NUL.
    let succeeded = unsafe {
        sys::set_var(addr(native_name.as_ptr()), addr(native_value.as_ptr()), native_value.len() as u32 - 1, LV_VAR | GVF_LOCAL_ONLY)
    } != 0;
    if succeeded {
        record_change(name, Some(value));
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub unsafe fn unsetenv(name: &OsStr) -> io::Result<()> {
    if !crate::sys::thread::is_dos_process() {
        return Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS variables require a DOS process"));
    }
    let native_name = native_var_name(name)?;
    // SAFETY: `name` is a valid NUL-terminated string.
    unsafe {
        if sys::delete_var(addr(native_name.as_ptr()), LV_VAR | GVF_LOCAL_ONLY) != 0
            || sys::io_err() == ERROR_OBJECT_NOT_FOUND
        {
            record_change(name, None);
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
}
