pub use super::common::Args;
use crate::ffi::{CStr, OsString};
use crate::ptr::with_exposed_provenance;
use crate::slice;
use crate::sys::pal::syscall::{self as sys, addr};
use crate::sys::pal::{from_native, read_system_name};
use crate::sync::OnceLock;

const WB_NUM_ARGS: usize = 28;
const WB_ARG_LIST: usize = 36;
const WB_ARG_SIZE: usize = 8;
const WB_ARG_LOCK: usize = 0;
const WB_ARG_NAME: usize = 4;

unsafe extern "C" {
    static __amiga_command_line: u32;
    static __amiga_command_length: u32;
    static __amiga_wb_message: u32;
}

static MAIN_ARGS: OnceLock<Vec<OsString>> = OnceLock::new();

pub(crate) fn init_args() {
    let _ = MAIN_ARGS.set(read_args());
}

pub fn args() -> Args {
    if let Some(arguments) = MAIN_ARGS.get() {
        return Args::new(arguments.clone());
    }
    // A bare Exec task has no AmigaDOS process for GetProgramName or NameFromLock.
    if !crate::sys::thread::is_dos_process() {
        return Args::new(Vec::new());
    }
    Args::new(read_args())
}

fn read_args() -> Vec<OsString> {
    // SAFETY: the startup object stores these values before Rust code runs.
    unsafe {
        if __amiga_wb_message != 0 {
            workbench_arguments(__amiga_wb_message as usize)
        } else {
            cli_arguments()
        }
    }
}

unsafe fn workbench_arguments(message: usize) -> Vec<OsString> {
    // SAFETY: `message` is the live WBStartup message for this process.
    unsafe {
        let count = with_exposed_provenance::<u32>(message + WB_NUM_ARGS).read() as usize;
        let list = with_exposed_provenance::<u32>(message + WB_ARG_LIST).read() as usize;
        (0..count).map(|index| workbench_argument(list + index * WB_ARG_SIZE)).collect()
    }
}

/// A NUL makes every file operation reject the path instead of opening another file.
fn unusable_argument(name: OsString) -> OsString {
    let mut argument = OsString::from("\0");
    argument.push(name);
    argument
}

/// `.` and `..` are ordinary AmigaDOS names, but `std` paths treat them as navigation.
fn has_dot_component(path: &[u8]) -> bool {
    let start = path.iter().rposition(|&byte| byte == b':').map_or(0, |index| index + 1);
    path[start..].split(|&byte| byte == b'/').any(|part| part == b"." || part == b"..")
}

/// Selected icons can live in different drawers, so a bare name would be ambiguous.
unsafe fn workbench_argument(entry: usize) -> OsString {
    // SAFETY: `entry` is a live WBArg, and Workbench holds its lock until we reply.
    unsafe {
        let lock = with_exposed_provenance::<u32>(entry + WB_ARG_LOCK).read();
        let name = with_exposed_provenance::<u32>(entry + WB_ARG_NAME).read() as usize;
        let name = if name == 0 {
            OsString::new()
        } else {
            from_native(CStr::from_ptr(with_exposed_provenance(name)).to_bytes())
        };
        let Ok(mut path) =
            read_system_name(|buffer, length| sys::name_from_lock(lock, buffer, length))
        else {
            return unusable_argument(name);
        };
        if !name.is_empty() {
            if !path.as_encoded_bytes().ends_with(b":") {
                path.push("/");
            }
            path.push(name);
        }
        if has_dot_component(path.as_encoded_bytes()) {
            return unusable_argument(path);
        }
        path
    }
}

unsafe fn cli_arguments() -> Vec<OsString> {
    let mut name = [0u8; 256];
    // SAFETY: the buffer is valid and its length is passed to the OS.
    let found = unsafe { sys::get_program_name(addr(name.as_mut_ptr()), name.len() as u32) } != 0;
    let end = if found { name.iter().position(|&byte| byte == 0).unwrap_or(name.len()) } else { 0 };
    let mut arguments = vec![from_native(&name[..end])];

    // SAFETY: AmigaDOS passes a command line that outlives the process.
    let line = unsafe {
        if __amiga_command_line == 0 {
            &[]
        } else {
            slice::from_raw_parts(
                with_exposed_provenance::<u8>(__amiga_command_line as usize),
                __amiga_command_length as usize,
            )
        }
    };
    arguments.extend(split_command_line(line).iter().map(|argument| from_native(argument)));
    arguments
}

fn is_separator(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0)
}

/// Splits using AmigaDOS quoting, where `*` escapes inside double quotes.
fn split_command_line(line: &[u8]) -> Vec<Vec<u8>> {
    let mut arguments = Vec::new();
    let mut index = 0;
    while index < line.len() {
        if is_separator(line[index]) {
            index += 1;
            continue;
        }

        let mut argument = Vec::new();
        if line[index] == b'"' {
            index += 1;
            while index < line.len() && line[index] != b'"' {
                if line[index] == b'*' && index + 1 < line.len() {
                    index += 1;
                    argument.push(match line[index] {
                        b'n' | b'N' => b'\n',
                        b'e' | b'E' => 0x1B,
                        other => other,
                    });
                } else {
                    argument.push(line[index]);
                }
                index += 1;
            }
            index += 1;
        } else {
            while index < line.len() && !is_separator(line[index]) {
                argument.push(line[index]);
                index += 1;
            }
        }
        arguments.push(argument);
    }
    arguments
}
