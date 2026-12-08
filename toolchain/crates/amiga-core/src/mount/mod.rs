//! expansion.library DOS node construction for fresh partitions.
#![doc = include_str!("guide.md")]

mod expansion;
pub use expansion::{HandlerImage, MountError, MountSpec, mount_default_filesystem, remove_dos_node};
