//! Operating system and library versions.
//!
//! A function that a library gained in a later version must not be called
//! on an earlier one: AmigaOS does not check, and the call runs whatever
//! lies before the library's jump table. Compare versions first:
//!
//! ```ignore
//! use std::os::amigaos::version;
//!
//! if version::os().major >= version::OS_3_0 {
//!     // graphics.library V39 calls are available
//! }
//! ```

use crate::ffi::CStr;
use crate::sys::syscall::{self as sys, addr};

/// Kickstart 2.04, the oldest release `std` supports.
pub const OS_2_04: u16 = 37;
/// Kickstart 3.0.
pub const OS_3_0: u16 = 39;
/// Kickstart 3.1.
pub const OS_3_1: u16 = 40;
/// Kickstart 3.1.4.
pub const OS_3_1_4: u16 = 46;
/// Kickstart 3.2.
pub const OS_3_2: u16 = 47;

/// A library's `lib_Version` and `lib_Revision`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u16,
    pub revision: u16,
}

/// Version of the running operating system, taken from `exec.library`.
pub fn os() -> Version {
    let (major, revision) = sys::exec_version();
    Version { major, revision }
}

/// Version of the library called `name`, such as `c"graphics.library"`, or
/// `None` if it cannot be opened.
///
/// The library is opened and closed again, so a disk library that is not in
/// memory is loaded. No "insert volume" requester appears.
pub fn library(name: &CStr) -> Option<Version> {
    crate::sys::env::without_requesters(|| {
        // SAFETY: `name` is NUL-terminated, and version 0 accepts any version.
        let base = unsafe { sys::open_library(addr(name.as_ptr()), 0) };
        if base == 0 {
            return None;
        }
        // SAFETY: `base` is open until CloseLibrary below.
        let (major, revision) = unsafe { sys::library_version(base) };
        // SAFETY: `base` came from OpenLibrary.
        unsafe { sys::close_library(base) };
        Some(Version { major, revision })
    })
}
