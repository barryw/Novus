//! AmigaOS bindings generated at build time from the NDK named by `AMIGA_NDK`
//! and the bundled Miggy1200 netdev v1 header.
//!
//! Each library has a handle, such as [`Dos`] or [`Intuition`](struct@Intuition), whose methods
//! are its vectors under their NDK names. Each library also has a module, such
//! as [`intuition`], with the raw vectors: the same names, the library base as
//! first argument, raw pointers throughout. NDK and netdev structures and
//! constants are in [`types`].
#![doc = include_str!("guide.md")]

#![no_std]
#![deny(missing_docs)]
#![feature(asm_experimental_arch)]

include!(concat!(env!("OUT_DIR"), "/ndk_bindings.rs"));

mod safe;
pub use safe::{IntoMutPtr, IntoPtr, TagValue, Tags};

pub mod exit;

/// Picasso96API.library vectors used by the safe display inventory.
#[cfg(target_arch = "m68k")]
pub mod p96;

/// Raw A6-relative calls to Amiga library vectors.
#[cfg(target_arch = "m68k")]
pub mod vector;

mod ffp;
mod support;

/// Functions supplied by the NDK's `amiga.lib` support library.
pub mod alib {
    use super::types::*;
    include!(concat!(env!("OUT_DIR"), "/alib.rs"));
}

/// Functions supplied by the NDK's `debug.lib` support library.
pub mod debug {
    use super::types::*;
    include!(concat!(env!("OUT_DIR"), "/debug.rs"));
}

/// Functions supplied by the NDK's `ddebug.lib` support library.
pub mod ddebug {
    use super::types::*;
    include!(concat!(env!("OUT_DIR"), "/ddebug.rs"));
}

/// Constants generated from NDK headers and the Miggy1200 netdev v1 header.
/// `types` remains available for existing callers.
pub use types as constants;

const _: () = assert!(constants::RETURN_OK == 0 && constants::RETURN_ERROR == 10 && constants::RETURN_FAIL == 20);

/// A library could not be opened at the version asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenError {
    /// The library's name.
    pub name: &'static core::ffi::CStr,
    /// The oldest version that would have been accepted; zero for a device or
    /// resource, which is not opened by version.
    pub version: u32,
}

impl core::fmt::Display for OpenError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "cannot open {}", self.name.to_str().unwrap_or("library"))?;
        if self.version != 0 {
            write!(f, " version {}", self.version)?;
        }
        Ok(())
    }
}

impl core::error::Error for OpenError {}

/// Returns ExecBase from its fixed location at absolute address 4.
#[inline(always)]
pub fn exec_base() -> exec::Base {
    // SAFETY: AmigaOS guarantees a valid ExecBase pointer at address 4.
    unsafe { (4 as *const exec::Base).read_volatile() }
}

/// True when the caller is a DOS process and not a plain Exec task. Every
/// vector that sends a DOS packet, in `dos.library` or in a library that
/// reads or writes files, needs a process: a task has no port for the reply.
pub fn in_process() -> bool {
    // SAFETY: ExecBase and its ThisTask are valid whenever a task runs.
    unsafe { (*(*exec_base()).ThisTask).tc_Node.ln_Type == types::NT_PROCESS as u8 }
}
