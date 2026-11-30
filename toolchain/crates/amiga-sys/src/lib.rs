//! Raw AmigaOS bindings generated at build time from the NDK named by `AMIGA_NDK`.
//!
//! Functions keep their NDK names and take the library base as the first argument,
//! for example `amiga_sys::OpenWindowTagList(intuition_base, null(), tags)`. Each
//! library also has a module with its `NAME` and `Base`, such as `amiga_sys::intuition`.
//! NDK header constants are available through `amiga_sys::constants`.
#![doc = include_str!("guide.md")]

#![no_std]
#![deny(missing_docs)]
#![feature(asm_experimental_arch)]

include!(concat!(env!("OUT_DIR"), "/ndk_bindings.rs"));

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

/// Constants generated from every NDK header. `types` remains available for existing callers.
pub use types as constants;

const _: () = assert!(constants::RETURN_OK == 0 && constants::RETURN_ERROR == 10 && constants::RETURN_FAIL == 20);

/// Returns ExecBase from its fixed location at absolute address 4.
#[inline(always)]
pub fn exec_base() -> exec::Base {
    // SAFETY: AmigaOS guarantees a valid ExecBase pointer at address 4.
    unsafe { (4 as *const exec::Base).read_volatile() }
}
