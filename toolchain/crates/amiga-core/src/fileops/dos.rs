use alloc::{ffi::CString, vec::Vec};
use crate::{Dos, FileError};

use super::FileOps;

/// AmigaDOS implementation of [`FileOps`].
///
/// Paths use Amiga Latin-1 and must not contain an embedded NUL. Writes use AmigaDOS file modes;
/// `write_replace` truncates an existing file before writing new bytes.
pub struct DosFiles<'a>(
    /// Open DOS library used for every operation.
    pub &'a Dos,
);

fn name(path: &str) -> Result<CString, FileError> {
    crate::args::latin1_cstring(path).ok_or(FileError::Open)
}

impl FileOps for DosFiles<'_> {
    type Error = FileError;

    fn read(&mut self, path: &str, limit: usize) -> Result<Option<Vec<u8>>, FileError> {
        self.0.read_optional_file(&name(path)?, limit)
    }

    fn exists(&mut self, path: &str) -> Result<bool, FileError> {
        self.0.path_exists(&name(path)?)
    }

    fn write_new(&mut self, path: &str, bytes: &[u8]) -> Result<(), FileError> {
        self.0.write_new_file(&name(path)?, bytes)
    }

    fn write_replace(&mut self, path: &str, bytes: &[u8]) -> Result<(), FileError> {
        self.0.write_file(&name(path)?, bytes)
    }

    fn rename(&mut self, old: &str, new: &str) -> Result<(), FileError> {
        self.0.rename_file(&name(old)?, &name(new)?)
    }

    fn remove(&mut self, path: &str) -> Result<(), FileError> {
        self.0.remove_file(&name(path)?)
    }

    fn same_target(&mut self, first: &str, second: &str) -> Result<bool, FileError> {
        let (first_dir, first_name) = super::parts(first).ok_or(FileError::Open)?;
        let (second_dir, second_name) = super::parts(second).ok_or(FileError::Open)?;
        // shortcut: settings filenames are ASCII; use AmigaDOS name matching for arbitrary Latin-1 names.
        if !first_name.eq_ignore_ascii_case(second_name) { return Ok(false); }
        self.0.same_lock(&name(first_dir)?, &name(second_dir)?)
    }
}
