//! Small RAII wrappers over `amiga-sys`: libraries, DOS, ports, and device I/O.
//!
//! Layer 2 of the SDK: native ownership, subsystems, and the unsafe FFI that
//! the safe `amiga` crate builds on. Subsystems are modules: [`args`],
//! [`reaction`], [`commodities`], [`handler`], [`arexx`], [`bsdsocket`],
//! [`nfs`], [`blockdev`], [`mount`], [`rdb`], [`hunk`], [`fileops`], [`qoi`],
//! [`game`], [`netdev`], and [`audio`], with [`Chip`] for data in chip RAM.
//!
//! Features: `alloc` (default) adds the modules that allocate and needs a
//! global allocator, from `std` or `runtime`. `std` adds `mem`; `runtime` adds
//! `runtime`, the compact `no_std` program runtime; either adds `hardware`,
//! `audio`, and the window layer in `display`. `resident` adds `resident`, support for
//! libraries, devices, classes, and ROM residents, which have no allocator:
//! build them with `default-features = false`, or with `alloc`, which then
//! uses an Exec heap, as `amiga`'s `resident` feature does for classes and
//! datatypes. `runtime` and `resident` each define the panic handler.
//!
//! Pure modules build and test on the host; code that calls AmigaOS is m68k only.
#![cfg_attr(target_arch = "m68k", doc = include_str!("guide.md"))]
#![no_std]
#![deny(missing_docs)]
#![cfg_attr(
    all(target_arch = "m68k", any(feature = "alloc", feature = "resident")),
    feature(asm_experimental_arch)
)]
#![cfg_attr(all(feature = "std", target_arch = "m68k"), feature(amigaos_ext))]
// `chip!` declares link sections for crates that forbid unsafe code.
#![cfg_attr(target_arch = "m68k", feature(allow_internal_unsafe), allow(internal_features))]

#[cfg(feature = "alloc")]
extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

#[cfg(target_arch = "m68k")]
mod memory_block;
#[cfg(target_arch = "m68k")]
pub use memory_block::{MemoryBlock, MemoryClass, VolatileWords};

pub mod miggy_profile;
#[cfg(any(test, all(target_arch = "m68k", any(feature = "std", feature = "runtime"))))]
mod profile_counters;
#[cfg(any(test, target_arch = "m68k"))]
mod display_template;
pub mod display_planar;
pub mod screen_mode;
pub use screen_mode::ScreenModePreference;

#[cfg(feature = "alloc")]
pub mod args;
#[cfg(feature = "alloc")]
pub use args::{parse_command_bytes, parse_command_line};

mod chip;
pub use chip::Chip;
pub mod game;

#[cfg(feature = "alloc")]
pub mod arexx;
#[cfg(feature = "alloc")]
pub mod blockdev;
#[cfg(feature = "alloc")]
pub mod fileops;
pub mod hunk;
#[cfg(feature = "alloc")]
pub mod nfs;
#[cfg(any(test, all(target_arch = "m68k", feature = "resident")))]
mod block_range;
#[cfg(any(test, all(target_arch = "m68k", feature = "resident")))]
mod miggy_sd_dma_policy;
pub mod qoi;
#[cfg(feature = "alloc")]
pub mod rdb;

#[cfg(target_arch = "m68k")]
mod os;
#[cfg(target_arch = "m68k")]
pub use os::*;

#[cfg(target_arch = "m68k")]
mod driver;
#[cfg(target_arch = "m68k")]
mod device;
#[cfg(all(target_arch = "m68k", feature = "alloc"))]
mod file;
#[cfg(target_arch = "m68k")]
mod command;
#[cfg(target_arch = "m68k")]
mod instance;
#[cfg(target_arch = "m68k")]
mod semaphore;
#[cfg(all(target_arch = "m68k", feature = "alloc"))]
mod worker;
#[cfg(target_arch = "m68k")]
pub use driver::{DriverLoadError, DriverName, is_device_resident};
#[cfg(target_arch = "m68k")]
pub use device::{DeviceRegistration, DeviceTask, HandlerStop, HandlerStopError};
#[cfg(all(target_arch = "m68k", feature = "alloc"))]
pub use file::{FileError, VolumeFlushError};
#[cfg(target_arch = "m68k")]
pub use instance::{InstanceError, InstancePorts, forward_instance, public_port_exists, public_ports_present, stop_public_instance};
#[cfg(target_arch = "m68k")]
pub use semaphore::{NamedSemaphore, SemaphoreError};
#[cfg(all(target_arch = "m68k", feature = "alloc"))]
pub use worker::{Work, Worker, WorkerError};

#[cfg(all(target_arch = "m68k", feature = "alloc"))]
pub mod bsdsocket;
#[cfg(target_arch = "m68k")]
pub mod netdev;
#[cfg(target_arch = "m68k")]
pub mod sana2;
#[cfg(target_arch = "m68k")]
pub mod commodities;
#[cfg(feature = "alloc")]
pub mod handler;
#[cfg(all(target_arch = "m68k", feature = "alloc"))]
pub mod mount;
#[cfg(all(target_arch = "m68k", feature = "alloc"))]
pub mod reaction;

// The window layer registers exit cleanup through std or the compact runtime.
#[cfg(all(target_arch = "m68k", any(feature = "std", feature = "runtime")))]
pub mod display;
#[cfg(all(target_arch = "m68k", any(feature = "std", feature = "runtime")))]
pub mod hardware;
#[cfg(any(test, all(target_arch = "m68k", any(feature = "std", feature = "runtime"))))]
mod rtg_bars;
#[cfg(any(test, all(target_arch = "m68k", any(feature = "std", feature = "runtime"))))]
mod rtg_fill;
#[cfg(any(test, all(target_arch = "m68k", feature = "alloc", any(feature = "std", feature = "runtime"))))]
mod rtg_dump;
#[cfg(all(target_arch = "m68k", any(feature = "std", feature = "runtime")))]
pub mod audio;
#[cfg(all(target_arch = "m68k", feature = "std"))]
pub mod mem;
#[cfg(all(target_arch = "m68k", feature = "runtime"))]
pub mod runtime;
#[cfg(all(target_arch = "m68k", feature = "resident"))]
pub mod resident;

/// Parses a nonempty ASCII decimal number, rejecting overflow.
pub fn parse_decimal_u32(s: &[u8]) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    s.iter().try_fold(0u32, |v, &c| {
        c.is_ascii_digit().then_some(())?;
        v.checked_mul(10)?.checked_add((c - b'0') as u32)
    })
}

/// Keeps a static string in the linked image under linker garbage collection.
///
/// The volatile read makes `cookie` reachable and does not print anything.
/// `amiga::version_cookie!` uses this for the AmigaOS `$VER:` string.
pub fn retain_static(cookie: &'static &'static str) {
    // SAFETY: `cookie` is a valid reference to a static.
    let _ = unsafe { core::ptr::read_volatile(cookie) };
}
