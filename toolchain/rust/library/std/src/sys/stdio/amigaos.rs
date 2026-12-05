use crate::ffi::CStr;
use crate::io;
use crate::ptr::with_exposed_provenance;
use crate::sync::atomic::{Atomic, AtomicU32, Ordering};
use crate::sys::pal::syscall::{self as sys, addr};

const MODE_NEWFILE: u32 = 1006;
const FILE_HANDLE_TYPE: usize = 8;
const WB_NUM_ARGS: usize = 28;
const WB_TOOL_WINDOW: usize = 32;
const WB_ARG_LIST: usize = 36;
const WB_ARG_NAME: usize = 4;
const CONSOLE_PREFIX: &[u8] = b"CON:0/20/640/160/";
const CONSOLE_SUFFIX: &[u8] = b"/CLOSE/WAIT\0";
const MAX_CONSOLE_TITLE: usize = 40;
const CONSOLE_NAME_SIZE: usize =
    CONSOLE_PREFIX.len() + MAX_CONSOLE_TITLE + CONSOLE_SUFFIX.len();

unsafe extern "C" {
    static __amiga_wb_message: u32;
}

const CONSOLE_UNOPENED: u32 = 0;
const CONSOLE_OPENING: u32 = 1;
const CONSOLE_READY: u32 = 2;
const CONSOLE_OPEN_WAIT_TICKS: u32 = 250;

static CONSOLE_STATE: Atomic<u32> = AtomicU32::new(CONSOLE_UNOPENED);
static CONSOLE: Atomic<u32> = AtomicU32::new(0);

pub struct Stdin;
pub struct Stdout;
pub struct Stderr;

/// Builds a console name titled after the program. `/` would end the title field.
unsafe fn default_console_name(message: usize, name: &mut [u8; CONSOLE_NAME_SIZE]) {
    // SAFETY: `message` is the live WBStartup message for this process.
    let title = unsafe {
        let count = with_exposed_provenance::<i32>(message + WB_NUM_ARGS).read();
        let list = with_exposed_provenance::<u32>(message + WB_ARG_LIST).read() as usize;
        let tool = if count > 0 && list != 0 {
            with_exposed_provenance::<u32>(list + WB_ARG_NAME).read() as usize
        } else {
            0
        };
        if tool == 0 {
            b"Program".as_slice()
        } else {
            CStr::from_ptr(with_exposed_provenance(tool)).to_bytes()
        }
    };
    let title = title.iter().take(MAX_CONSOLE_TITLE).map(|&byte| match byte {
        b'/' | 0..0x20 => b'_',
        other => other,
    });
    let bytes = CONSOLE_PREFIX.iter().copied().chain(title).chain(CONSOLE_SUFFIX.iter().copied());
    for (slot, byte) in name.iter_mut().zip(bytes) {
        *slot = byte;
    }
}

/// The tool window comes from an icon, which may be untrusted. Opening any other
/// name with `MODE_NEWFILE` would truncate that file.
fn is_console_name(name: &[u8]) -> bool {
    name.get(..4).is_some_and(|device| {
        device.eq_ignore_ascii_case(b"CON:") || device.eq_ignore_ascii_case(b"RAW:")
    })
}

/// Returns a stream supplied by the launcher. `NIL:` has no handler port.
unsafe fn inherited_output() -> u32 {
    // SAFETY: a non-zero Output() is a BPTR to a live FileHandle.
    unsafe {
        let handle = sys::output();
        if handle != 0
            && with_exposed_provenance::<u32>(((handle as usize) << 2) + FILE_HANDLE_TYPE).read() != 0
        {
            handle
        } else {
            0
        }
    }
}

/// Opens the Workbench console on first use. Its window stays up until the user closes it.
fn workbench_console(message: u32) -> u32 {
    // SAFETY: `message` stays live until exit, and one thread wins the right to open.
    unsafe {
        let inherited = inherited_output();
        if inherited != 0 {
            return inherited;
        }
        let opener = CONSOLE_STATE
            .compare_exchange(CONSOLE_UNOPENED, CONSOLE_OPENING, Ordering::AcqRel, Ordering::Acquire)
            .is_ok();
        if opener {
            let message = message as usize;
            let mut default_name = [0u8; CONSOLE_NAME_SIZE];
            let tool_window = with_exposed_provenance::<u32>(message + WB_TOOL_WINDOW).read();
            let usable = tool_window != 0
                && is_console_name(
                    CStr::from_ptr(with_exposed_provenance(tool_window as usize)).to_bytes(),
                );
            let name = if usable {
                tool_window
            } else {
                default_console_name(message, &mut default_name);
                addr(default_name.as_ptr())
            };
            let console = sys::open(name, MODE_NEWFILE);
            if console != 0 {
                crate::sys::pal::register_exit_handler();
            }
            CONSOLE.store(console, Ordering::Release);
            CONSOLE_STATE.store(CONSOLE_READY, Ordering::Release);
            return console;
        }
        // A crash while another thread opens the console must not block diagnostics forever.
        for _ in 0..CONSOLE_OPEN_WAIT_TICKS {
            if CONSOLE_STATE.load(Ordering::Acquire) == CONSOLE_READY {
                break;
            }
            sys::delay(1);
        }
        CONSOLE.load(Ordering::Acquire)
    }
}

/// Closes the console at exit. This blocks until the user closes its window.
pub(crate) unsafe fn close_workbench_console() {
    // SAFETY: called once during process exit, after all other output.
    unsafe {
        let console = CONSOLE.swap(0, Ordering::AcqRel);
        if console != 0 {
            sys::close(console);
        }
    }
}

pub(crate) fn input_handle() -> u32 {
    // SAFETY: startup sets the message before Rust runs. Input has no preconditions.
    unsafe {
        match __amiga_wb_message {
            0 => sys::input(),
            message => workbench_console(message),
        }
    }
}

pub(crate) fn output_handle() -> u32 {
    // SAFETY: startup sets the message before Rust runs. Output has no preconditions.
    unsafe {
        match __amiga_wb_message {
            0 => sys::output(),
            message => workbench_console(message),
        }
    }
}

fn read_handle(handle: u32, buffer: &mut [u8]) -> io::Result<usize> {
    // No console could be opened.
    if handle == 0 {
        return Ok(0);
    }
    let length = buffer.len().min(i32::MAX as usize) as u32;
    // SAFETY: the handle comes from DOS and the buffer is writable for `length`.
    let count = unsafe { sys::read(handle, addr(buffer.as_mut_ptr()), length) } as i32;
    crate::sys::thread::check_break();
    if count < 0 { Err(io::Error::last_os_error()) } else { Ok(count as usize) }
}

fn write_handle(handle: u32, buffer: &[u8]) -> io::Result<usize> {
    // No console could be opened, so output is discarded.
    if handle == 0 {
        return Ok(buffer.len());
    }
    let length = buffer.len().min(i32::MAX as usize) as u32;
    // SAFETY: the handle comes from DOS and the buffer is readable for `length`.
    let count = unsafe { sys::write(handle, addr(buffer.as_ptr()), length) } as i32;
    crate::sys::thread::check_break();
    if count < 0 { Err(io::Error::last_os_error()) } else { Ok(count as usize) }
}

pub(crate) fn error_handle() -> u32 {
    unsafe {
        if __amiga_wb_message != 0 {
            return workbench_console(__amiga_wb_message);
        }
        if sys::dos_version() >= 47 { sys::error_output() } else { sys::output() }
    }
}

impl Stdin {
    pub const fn new() -> Stdin {
        Stdin
    }
}

impl io::Read for Stdin {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if !crate::sys::thread::is_dos_process() {
            return Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS stdio requires a DOS process"));
        }
        read_handle(input_handle(), buffer)
    }
}

impl Stdout {
    pub const fn new() -> Stdout {
        Stdout
    }
}

impl io::Write for Stdout {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if !crate::sys::thread::is_dos_process() {
            return Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS stdio requires a DOS process"));
        }
        write_handle(output_handle(), buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Stderr {
    pub const fn new() -> Stderr {
        Stderr
    }
}

impl io::Write for Stderr {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if !crate::sys::thread::is_dos_process() {
            return Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS stdio requires a DOS process"));
        }
        write_handle(error_handle(), buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub const STDIN_BUF_SIZE: usize = 1024;

pub fn is_ebadf(_error: &io::Error) -> bool {
    false
}

pub fn panic_output() -> Option<impl io::Write> {
    Some(Stderr::new())
}
