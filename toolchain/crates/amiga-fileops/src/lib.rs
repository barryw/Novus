//! File operations shared by settings stores and their AmigaDOS adapters.
#![doc = include_str!("guide.md")]
#![no_std]
#![deny(missing_docs)]

extern crate alloc;

use alloc::vec::Vec;

#[cfg(target_arch = "m68k")]
mod dos;
#[cfg(target_arch = "m68k")]
pub use dos::DosFiles;

#[cfg(any(target_arch = "m68k", test))]
fn parts(path: &str) -> Option<(&str, &str)> {
    let slash = path.rfind([':', '/'])?;
    Some((&path[..=slash], &path[slash + 1..]))
}

/// File operations needed by settings stores that stage writes and rename files.
///
/// Paths use the host's native syntax. Implementations distinguish a missing
/// file from a read error and enforce the caller's read size limit.
pub trait FileOps {
    /// Backend-specific error type.
    type Error;

    /// Reads at most `limit` bytes; returns `None` only when `path` is absent.
    fn read(&mut self, path: &str, limit: usize) -> Result<Option<Vec<u8>>, Self::Error>;
    /// Reports whether `path` exists, propagating lookup errors.
    fn exists(&mut self, path: &str) -> Result<bool, Self::Error>;
    /// Creates a file and fails if its target name already exists.
    fn write_new(&mut self, path: &str, bytes: &[u8]) -> Result<(), Self::Error>;
    /// Replaces file contents; callers stage important data before using this.
    fn write_replace(&mut self, path: &str, bytes: &[u8]) -> Result<(), Self::Error>;
    /// Renames `old` to `new` using backend filesystem semantics.
    fn rename(&mut self, old: &str, new: &str) -> Result<(), Self::Error>;
    /// Removes `path`, returning an error when deletion fails.
    fn remove(&mut self, path: &str) -> Result<(), Self::Error>;
    /// Checks whether two paths name the same file on the same filesystem.
    fn same_target(&mut self, first: &str, second: &str) -> Result<bool, Self::Error>;
}

#[cfg(test)]
mod tests {
    use super::parts;

    #[test]
    fn splits_amiga_volume_and_directory_paths() {
        assert_eq!(parts("ENV:NetStack.prefs"), Some(("ENV:", "NetStack.prefs")));
        assert_eq!(parts("SYS:Prefs/netstack.prefs"), Some(("SYS:Prefs/", "netstack.prefs")));
        assert_eq!(parts("netstack.prefs"), None);
    }
}
