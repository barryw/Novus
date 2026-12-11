use crate::ffi::{CStr, OsStr, OsString};
use crate::ptr::{with_exposed_provenance, with_exposed_provenance_mut};
use crate::sys::pal::syscall::{self as sys, addr};
use crate::sys::pal::{ERROR_OBJECT_NOT_FOUND, from_native, to_native};
use crate::sync::{Mutex, OnceLock};
use crate::sys::thread::is_main;
use crate::{fmt, fs, io};

const LV_VAR: u32 = 0;
const GVF_GLOBAL_ONLY: u32 = 0x100;
const GVF_LOCAL_ONLY: u32 = 0x200;
const GVF_BINARY_VAR: u32 = 0x400;
const PROCESS_LOCAL_VARS: usize = 208;
const LOCAL_VAR_TYPE: usize = 8;
const LOCAL_VAR_NAME: usize = 10;
const NO_REQUESTERS: u32 = u32::MAX;

/// A local variable's native name and value, each NUL-ended.
type Native = (Vec<u8>, Vec<u8>);

/// Every change `set_var` and `remove_var` made, on any thread. The program
/// has one environment: these changes over its local variables, over the
/// global `ENV:` variables.
static CHANGES: Mutex<Vec<(OsString, Option<OsString>)>> = Mutex::new(Vec::new());

/// The main process's local variables as the program started, which every
/// other thread sees under [`CHANGES`]. A thread's or worker's process gets
/// no copy of them: `CreateNewProc` that cannot make the copy loses the new
/// process and its stack (dos.library 47, `toolchain/OS_DEFECTS.md`), and a
/// copy would not see later changes. The main thread reads its own process's
/// variables as they are now, so it also sees what it sets through
/// dos.library directly; other threads do not.
static STARTING: OnceLock<Vec<Native>> = OnceLock::new();

/// Each local variable of the main process that `set_var` or `remove_var`
/// changed, by its native name, with the value it had before (NUL-ended), or
/// none. A command runs in the Shell's process, whose variables are not the
/// program's: they are put back when the program ends, as a Rust program's
/// environment ends with it. Only the main thread uses the list.
static mut SHELL_VARIABLES: Vec<(Vec<u8>, Option<Vec<u8>>)> = Vec::new();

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

/// The calling process's local variables (not its aliases), from its own
/// list, which only it changes. A name `GetVar` could not be given is left out.
fn process_variables() -> Vec<Native> {
    let mut values = Vec::new();
    if !crate::sys::thread::is_dos_process() {
        return values;
    }
    // SAFETY: the current DOS process owns this list, and every live LocalVar
    // has a name. GetVar does not change the list.
    unsafe {
        let process = sys::find_task(0) as usize;
        let tail = process + PROCESS_LOCAL_VARS + 4;
        let mut node = with_exposed_provenance::<u32>(process + PROCESS_LOCAL_VARS).read() as usize;
        while node != 0 && node != tail {
            let next = with_exposed_provenance::<u32>(node).read() as usize;
            if with_exposed_provenance::<u8>(node + LOCAL_VAR_TYPE).read() == LV_VAR as u8 {
                let name = with_exposed_provenance::<u32>(node + LOCAL_VAR_NAME).read() as usize;
                if name != 0 {
                    let name = CStr::from_ptr(with_exposed_provenance(name)).to_bytes();
                    if let Ok(name) = native_var_name(&from_native(name)) {
                        if let Some(value) = read_native(&name, LV_VAR | GVF_LOCAL_ONLY | GVF_BINARY_VAR) {
                            values.push((name, value));
                        }
                    }
                }
            }
            node = next;
        }
    }
    values
}

/// Records the main process's local variables for the other threads. Called
/// once by `init`, on the main task, before any other thread exists.
pub(crate) fn record_starting_variables() {
    let _ = STARTING.set(process_variables());
}

fn from_native_pair((name, value): &Native) -> (OsString, OsString) {
    (from_native(&name[..name.len() - 1]), from_native(&value[..value.len() - 1]))
}

pub fn env() -> Env {
    let mut values: Vec<_> = if is_main() {
        process_variables().iter().map(from_native_pair).collect()
    } else {
        STARTING.get().map_or(Vec::new(), |starting| starting.iter().map(from_native_pair).collect())
    };
    for (name, value) in CHANGES.lock().unwrap().iter() {
        values.retain(|(key, _)| !same_name(key, name));
        if let Some(value) = value {
            values.push((name.clone(), value.clone()));
        }
    }
    if !crate::sys::thread::is_dos_process() {
        return Env { values: values.into_iter() };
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
/// The outermost call records the process's setting, which is put back if
/// the thread ends inside `call`: a command runs in the Shell's process.
pub(crate) fn without_requesters<T>(call: impl FnOnce() -> T) -> T {
    if !crate::sys::thread::is_dos_process() {
        return call();
    }
    let changed = crate::sys::thread::changed();
    // SAFETY: FindTask(NULL) returns this process, which contains pr_WindowPtr.
    // A non-null record is this thread's own.
    unsafe {
        let process = sys::find_task(0) as usize;
        let window = with_exposed_provenance_mut::<u32>(process + sys::PROCESS_WINDOW_PTR);
        let saved = window.read_volatile();
        let outermost = !changed.is_null() && (*changed).window.is_none();
        if outermost {
            (*changed).window = Some(saved);
        }
        window.write_volatile(NO_REQUESTERS);
        let result = call();
        window.write_volatile(saved);
        if outermost {
            (*changed).window = None;
        }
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
    if is_main() {
        return getvar(name, GVF_BINARY_VAR);
    }
    let native = native_var_name(name).ok()?;
    let starting = STARTING.get().and_then(|starting| {
        starting.iter().find(|(key, _)| key.eq_ignore_ascii_case(&native))
    });
    match starting {
        Some((_, value)) => Some(from_native(&value[..value.len() - 1])),
        None => getvar(name, GVF_GLOBAL_ONLY | GVF_BINARY_VAR),
    }
}

/// The local variables a child started by `Command` is given before the
/// command's own, by native name; `None` deletes the child's copy. `copied`
/// says the OS copies the caller's variables to the child: on the main
/// thread they hold all but other threads' changes.
pub(crate) fn for_child(copied: bool) -> io::Result<Vec<(Vec<u8>, Option<Vec<u8>>)>> {
    let mut variables: Vec<_> = match STARTING.get() {
        Some(starting) if !copied => starting.iter().map(|(name, value)| (name.clone(), Some(value.clone()))).collect(),
        _ => Vec::new(),
    };
    for (name, value) in CHANGES.lock().unwrap().iter() {
        variables.push((native_var_name(name)?, value.as_deref().map(to_native).transpose()?));
    }
    Ok(variables)
}

fn getvar(name: &OsStr, flags: u32) -> Option<OsString> {
    if !crate::sys::thread::is_dos_process() {
        return None;
    }
    let name = native_var_name(name).ok()?;
    read_native(&name, flags).map(|value| from_native(&value[..value.len() - 1]))
}

/// The value of the variable named by the NUL-ended `name`, as `GetVar`
/// reads it with `flags`, NUL-ended; `None` when there is none.
fn read_native(name: &[u8], flags: u32) -> Option<Vec<u8>> {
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
            buffer.truncate(length.min(needed));
            buffer.push(0);
            return Some(buffer);
        }
        let size = needed.checked_add(1).filter(|&size| size <= i32::MAX as usize)?;
        buffer.try_reserve_exact(size - buffer.len()).ok()?;
        buffer.resize(size, 0);
    }
}

/// Records the local value of the variable named by the NUL-ended `name`
/// before the main thread first changes it, for [`put_back_variables`].
/// Called on the main thread only.
fn remember_variable(name: &[u8]) {
    crate::sys::pal::register_exit_handler();
    // SAFETY: only the main thread uses the list.
    let variables = unsafe { &mut *(&raw mut SHELL_VARIABLES) };
    if variables.iter().any(|(known, _)| known.eq_ignore_ascii_case(name)) {
        return;
    }
    let original = read_native(name, LV_VAR | GVF_LOCAL_ONLY | GVF_BINARY_VAR);
    variables.push((name.to_vec(), original));
}

/// Gives the main process's local variables back the values they had before
/// the program changed them. Called once by the exit path, on the main task.
pub(crate) fn put_back_variables() {
    if !crate::sys::thread::is_main() {
        return;
    }
    // SAFETY: only the main thread uses the list, and the program ends on it.
    let variables = unsafe { crate::mem::take(&mut *(&raw mut SHELL_VARIABLES)) };
    for (name, original) in variables.iter().rev() {
        // SAFETY: the name and value are NUL-ended; the value's length excludes its NUL.
        unsafe {
            match original {
                Some(value) => sys::set_var(addr(name.as_ptr()), addr(value.as_ptr()), value.len() as u32 - 1, LV_VAR | GVF_LOCAL_ONLY),
                None => sys::delete_var(addr(name.as_ptr()), LV_VAR | GVF_LOCAL_ONLY),
            };
        }
    }
}

// The main thread also changes its process's own variables, which the OS
// copies to what it starts from it; another thread's process has none.

pub unsafe fn setenv(name: &OsStr, value: &OsStr) -> io::Result<()> {
    let native_name = native_var_name(name)?;
    let native_value = to_native(value)?;
    if is_main() {
        remember_variable(&native_name);
        // SAFETY: both strings are valid. The value length excludes its NUL.
        let succeeded = unsafe {
            sys::set_var(addr(native_name.as_ptr()), addr(native_value.as_ptr()), native_value.len() as u32 - 1, LV_VAR | GVF_LOCAL_ONLY)
        } != 0;
        if !succeeded {
            return Err(io::Error::last_os_error());
        }
    }
    record_change(name, Some(value));
    Ok(())
}

pub unsafe fn unsetenv(name: &OsStr) -> io::Result<()> {
    let native_name = native_var_name(name)?;
    if is_main() {
        remember_variable(&native_name);
        // SAFETY: `name` is a valid NUL-terminated string.
        unsafe {
            if sys::delete_var(addr(native_name.as_ptr()), LV_VAR | GVF_LOCAL_ONLY) == 0
                && sys::io_err() != ERROR_OBJECT_NOT_FOUND
            {
                return Err(io::Error::last_os_error());
            }
        }
    }
    record_change(name, None);
    Ok(())
}
