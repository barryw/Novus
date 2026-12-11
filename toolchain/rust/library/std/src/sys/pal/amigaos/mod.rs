//! AmigaOS platform layer.
//!
//! OS calls are hand-written in `syscall` so building `std` never needs the NDK.
//! Process startup and shutdown live in the `amiga-link` startup object.

#![deny(unsafe_op_in_unsafe_fn)]

mod crash;
pub(crate) mod held;
pub(crate) use crash::capture_callers;
pub(crate) use crash::locate as locate_hunk;
pub(crate) use crash::symbol_name;
pub mod syscall;

pub(crate) use self::crash::{check_stack, prepare_thread};
use self::syscall as sys;
use crate::ffi::{OsStr, OsString};
use crate::io as std_io;
use crate::path::Path;
use crate::sync::atomic::{AtomicBool, Ordering};

pub const RETURN_FAIL: i32 = 20;
pub const SHARED_LOCK: u32 = -2i32 as u32;
pub const ERROR_LINE_TOO_LONG: u32 = 120;
pub const ERROR_OBJECT_EXISTS: u32 = 203;
pub const ERROR_OBJECT_NOT_FOUND: u32 = 205;
pub const ERROR_NO_MORE_ENTRIES: u32 = 232;

const MAX_SYSTEM_NAME: usize = 8192;

unsafe extern "C" {
    fn __amiga_register_exit_handlers(
        quiesce: unsafe extern "C" fn(),
        cleanup: unsafe extern "C" fn(),
        abort_worker: unsafe extern "C" fn(),
    ) -> i32;
}

// AmigaOS keeps the CLI's directory lock on our process, so it must be restored.
// Only the main thread uses this.
static mut ORIGINAL_DIRECTORY: Option<u32> = None;

const MAX_EXIT_CALLBACKS: usize = 8;

// Protected by Forbid until exit, when only the main thread remains.
static mut EXIT_CALLBACKS: [Option<fn()>; MAX_EXIT_CALLBACKS] = [None; MAX_EXIT_CALLBACKS];
static mut EXIT_CALLBACK_COUNT: usize = 0;
static EXIT_HANDLER_REGISTERED: AtomicBool = AtomicBool::new(false);

pub(crate) fn add_exit_callback(callback: fn()) -> bool {
    // SAFETY: Forbid excludes other threads, and the index is checked against the table.
    unsafe {
        sys::forbid();
        let added = EXIT_CALLBACK_COUNT < MAX_EXIT_CALLBACKS;
        if added {
            EXIT_CALLBACKS[EXIT_CALLBACK_COUNT] = Some(callback);
            EXIT_CALLBACK_COUNT += 1;
        }
        sys::permit();
        added
    }
}

unsafe extern "C" fn release_process_resources() {
    crash::check_stack(false);
    // SAFETY: called once by the startup code, and no other thread remains.
    unsafe {
        while EXIT_CALLBACK_COUNT > 0 {
            EXIT_CALLBACK_COUNT -= 1;
            if let Some(callback) = EXIT_CALLBACKS[EXIT_CALLBACK_COUNT] {
                callback();
            }
        }
        // Once the callbacks have waited for child processes, which close
        // the files they were given, and before the heap goes.
        held::release_all();
        // A call the program ended inside, then a set_current_dir before it,
        // then the variables: what a Shell command changed in the Shell's process.
        crate::sys::thread::put_back_main();
        if let Some(original) = ORIGINAL_DIRECTORY {
            sys::unlock(sys::current_dir(original));
            ORIGINAL_DIRECTORY = None;
        }
        crate::sys::env::put_back_variables();
        crate::sys::thread::shutdown_main();
        crate::sys::time::release_clock();
        crate::sys::alloc::amigaos::release_all();
        crate::sys::stdio::close_workbench_console();
    }
}

unsafe extern "C" fn quiesce_threads() {
    crate::sys::thread::stop_other_threads();
}

pub(crate) fn register_exit_handler() {
    // Separate linked std copies each own threads and cleanup state.
    unsafe {
        sys::forbid();
        let failed = !EXIT_HANDLER_REGISTERED.load(Ordering::Relaxed)
            && __amiga_register_exit_handlers(
                quiesce_threads,
                release_process_resources,
                crate::sys::thread::abort_owned_worker,
            ) == 0;
        if !failed {
            EXIT_HANDLER_REGISTERED.store(true, Ordering::Relaxed);
        }
        sys::permit();
        if failed {
            panic!("too many Amiga runtime exit handlers");
        }
    }
}

/// Records the lock replaced by `CurrentDir`, keeping only the process's original.
pub(crate) unsafe fn remember_directory(previous: u32) {
    register_exit_handler();
    // SAFETY: `previous` is the lock just returned by CurrentDir.
    unsafe {
        // AmigaDOS releases a thread's current directory when its process ends.
        if crate::sys::thread::is_worker() {
            sys::unlock(previous);
        } else if let None = ORIGINAL_DIRECTORY {
            ORIGINAL_DIRECTORY = Some(previous);
        } else {
            sys::unlock(previous);
        }
    }
}

/// Runs `run` with `lock` as the calling process's current directory, then
/// makes the previous one current again. `owned` says the lock is the
/// caller's, to be unlocked once it is no longer current. The thread records
/// the previous directory while `run` runs, so that it is put back, and an
/// owned lock unlocked, if the thread ends inside `run`: a command runs in
/// the Shell's process. `std` does not nest these scopes.
///
/// # Safety
/// The caller must be a DOS process, and `lock` a lock on a directory that
/// stays held while it is current.
pub(crate) unsafe fn with_current_dir<T>(lock: u32, owned: bool, run: impl FnOnce() -> T) -> T {
    let changed = crate::sys::thread::changed();
    // SAFETY: as the caller promises; a non-null record is this thread's own.
    unsafe {
        let previous = sys::current_dir(lock);
        let recorded = !changed.is_null() && (*changed).directory.is_none();
        if recorded {
            (*changed).directory = Some((previous, owned));
        }
        let result = run();
        if recorded {
            (*changed).directory = None;
        }
        let replaced = sys::current_dir(previous);
        if owned {
            sys::unlock(replaced);
        }
        result
    }
}

/// Programs built with `+inline-fpu` use 68040/68060 FPU instructions, which
/// 68LC040/68EC040 and 68020/68030 (even with a 68881/68882) cannot execute.
/// Exec sets AFF_FPU40 (bit 6 of AttnFlags) only for an on-chip FPU.
#[cfg(target_feature = "inline-fpu")]
fn require_inline_fpu() {
    const ATTN_FLAGS: usize = 296;
    const AFF_FPU40: u16 = 1 << 6;
    // SAFETY: AmigaOS guarantees a valid ExecBase pointer at address 4.
    let flags = unsafe {
        let exec = crate::ptr::with_exposed_provenance::<u32>(4).read_volatile();
        crate::ptr::with_exposed_provenance::<u16>(exec as usize + ATTN_FLAGS).read()
    };
    if flags & AFF_FPU40 == 0 {
        let message = b"This program needs a 68040/68060 with FPU (built with inline-fpu).\n";
        // SAFETY: dos.library is open (startup object) and the buffer outlives the call.
        unsafe {
            let handle = sys::output();
            if handle != 0 {
                sys::write(handle, sys::addr(message.as_ptr()), message.len() as u32);
            }
        }
        process_exit(RETURN_FAIL);
    }
}

// SAFETY: must be called only once during runtime initialization.
pub unsafe fn init(_argc: isize, _argv: *const *const u8, _sigpipe: u8) {
    #[cfg(target_feature = "inline-fpu")]
    require_inline_fpu();
    crash::install();
    // SAFETY: the runtime calls this once, before any other thread exists.
    unsafe { crate::sys::thread::init_main() };
    // `rt::init` recorded the main thread's ID before the task had
    // thread-local storage, which drops a value set without it: that ID is
    // no thread's. Record the one the main thread keeps from now on.
    // SAFETY: called once more, still before any other thread exists.
    unsafe { crate::thread::main_thread::set(crate::thread::current_id()) };
    crate::sys::env::record_starting_variables();
    crate::sys::args::init_args();
    crate::sys::paths::init_current_exe();
    register_exit_handler();
}

// SAFETY: must be called only once during runtime cleanup.
pub unsafe fn cleanup() {}

pub fn unsupported<T>() -> std_io::Result<T> {
    Err(unsupported_err())
}

pub fn unsupported_err() -> std_io::Error {
    std_io::Error::UNSUPPORTED_PLATFORM
}

pub fn process_exit(code: i32) -> ! {
    crate::sys::thread::exit_program(code)
}

pub fn abort_internal() -> ! {
    process_exit(RETURN_FAIL)
}

/// Converts Rust text to a NUL-terminated Latin-1 AmigaOS string.
pub(crate) fn to_native(text: &OsStr) -> std_io::Result<Vec<u8>> {
    let bytes = text.as_encoded_bytes();
    if bytes.contains(&0) {
        return Err(std_io::const_error!(std_io::ErrorKind::InvalidInput, "text contains a NUL"));
    }
    let mut native = Vec::with_capacity(bytes.len() + 1);
    match crate::str::from_utf8(bytes) {
        Ok(text) => {
            for character in text.chars() {
                let code = u32::from(character);
                if code > 0xFF {
                    return Err(std_io::const_error!(
                        std_io::ErrorKind::InvalidInput,
                        "text cannot be represented in Latin-1",
                    ));
                }
                native.push(code as u8);
            }
        }
        // Non-UTF-8 strings came from the OS or the caller as raw bytes.
        Err(_) => native.extend_from_slice(bytes),
    }
    native.push(0);
    Ok(native)
}

pub(crate) fn from_native(bytes: &[u8]) -> OsString {
    bytes.iter().map(|&byte| char::from(byte)).collect::<String>().into()
}

/// Maps Rust path conventions onto AmigaDOS, where `/` alone means parent.
/// `Vol:/x` becomes `Vol:x`, `..` becomes an empty component, and `.` is removed.
fn normalize_path(path: &[u8]) -> Vec<u8> {
    let split = path.iter().rposition(|&byte| byte == b':').map_or(0, |index| index + 1);
    let (volume, mut rest) = path.split_at(split);
    if split > 0 && rest.first() == Some(&b'/') {
        rest = &rest[1..];
    }

    let mut output = volume.to_vec();
    let mut first = true;
    let mut ends_with_parent = false;
    for component in rest.split(|&byte| byte == b'/') {
        ends_with_parent = component == b"..";
        if component == b"." {
            continue;
        }
        if !first {
            output.push(b'/');
        }
        first = false;
        if !ends_with_parent {
            output.extend_from_slice(component);
        }
    }
    if ends_with_parent {
        output.push(b'/');
    }
    output
}

pub(crate) fn native_path(path: &Path) -> std_io::Result<Vec<u8>> {
    let native = to_native(path.as_os_str())?;
    let mut normalized = normalize_path(&native[..native.len() - 1]);
    normalized.push(0);
    Ok(normalized)
}

/// Calls an OS function that fills a name buffer, growing it when necessary.
pub(crate) fn read_system_name(mut read: impl FnMut(u32, u32) -> u32) -> std_io::Result<OsString> {
    let mut buffer = vec![0u8; 256];
    loop {
        if read(sys::addr(buffer.as_mut_ptr()), buffer.len() as u32) != 0 {
            let end = buffer.iter().position(|&byte| byte == 0).unwrap_or(buffer.len());
            return Ok(from_native(&buffer[..end]));
        }
        // SAFETY: IoErr has no preconditions.
        let code = unsafe { sys::io_err() };
        if code != ERROR_LINE_TOO_LONG || buffer.len() >= MAX_SYSTEM_NAME {
            return Err(std_io::Error::from_raw_os_error(code as i32));
        }
        buffer.resize(buffer.len() * 2, 0);
    }
}
