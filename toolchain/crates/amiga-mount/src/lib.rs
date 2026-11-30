//! expansion.library DOS node construction for fresh partitions.
#![doc = include_str!("guide.md")]
#![no_std]
#![deny(missing_docs)]

#[cfg(target_arch = "m68k")]
mod expansion;
#[cfg(target_arch = "m68k")]
pub use expansion::{HandlerImage, MountError, MountSpec, mount_default_filesystem, remove_dos_node};
