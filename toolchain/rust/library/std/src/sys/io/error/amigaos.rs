use crate::fmt::{self, Write};
use crate::io::ErrorKind;
use crate::sys::pal::syscall::{self as sys, addr};

pub fn errno() -> i32 {
    // SAFETY: IoErr has no preconditions.
    unsafe { sys::io_err() as i32 }
}

pub fn is_interrupted(code: i32) -> bool {
    code == 304
}

pub fn decode_error_kind(code: i32) -> ErrorKind {
    match code {
        103 => ErrorKind::OutOfMemory,
        105 | 202 | 241 => ErrorKind::ResourceBusy,
        114..=120 | 211 | 220 | 240 | 243 => ErrorKind::InvalidInput,
        203 => ErrorKind::AlreadyExists,
        201 | 204 | 205 | 218 | 226 => ErrorKind::NotFound,
        206 | 210 => ErrorKind::InvalidFilename,
        122 | 213 | 225 | 235 => ErrorKind::InvalidData,
        207 => ErrorKind::FileTooLarge,
        209 | 236 => ErrorKind::Unsupported,
        212 => ErrorKind::InvalidInput,
        214 => ErrorKind::ReadOnlyFilesystem,
        215 => ErrorKind::CrossesDevices,
        216 => ErrorKind::DirectoryNotEmpty,
        217 => ErrorKind::FilesystemLoop,
        219 => ErrorKind::NotSeekable,
        221 => ErrorKind::StorageFull,
        222 | 223 | 224 | 305 => ErrorKind::PermissionDenied,
        242 => ErrorKind::TimedOut,
        304 => ErrorKind::Interrupted,
        _ => ErrorKind::Uncategorized,
    }
}

pub fn format_error(code: i32, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    let mut buffer = [0u8; 84];
    // SAFETY: the buffer is valid and its length is passed to the OS.
    let length =
        unsafe { sys::fault(code as u32, 0, addr(buffer.as_mut_ptr()), buffer.len() as u32) } as i32;
    if length <= 0 {
        return write!(formatter, "AmigaDOS error {code}");
    }
    // Fault's count can include the terminating NUL.
    let written = &buffer[..(length as usize).min(buffer.len())];
    for &byte in written.iter().take_while(|&&byte| byte != 0) {
        formatter.write_char(char::from(byte))?;
    }
    Ok(())
}
