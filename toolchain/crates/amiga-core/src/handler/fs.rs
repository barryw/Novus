//! What a handler written with `#[amiga_handler]` implements: the
//! [`FileSystem`] trait, its paths, entries, and DOS error codes.

use alloc::string::String;
use alloc::vec::Vec;

/// An AmigaDOS error code: the `Res2` of a failed packet and what `IoErr`
/// returns to the program that sent it. Values are `ERROR_*` of `dos/dos.h`;
/// any other code can be made with `Error(code)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error(pub i32);

impl Error {
    /// `ERROR_NO_FREE_STORE`: out of memory.
    pub const NO_FREE_STORE: Self = Self(103);
    /// `ERROR_OBJECT_IN_USE`: locked or open elsewhere.
    pub const OBJECT_IN_USE: Self = Self(202);
    /// `ERROR_OBJECT_EXISTS`: the name is taken.
    pub const OBJECT_EXISTS: Self = Self(203);
    /// `ERROR_DIR_NOT_FOUND`: a directory in the path is missing.
    pub const DIR_NOT_FOUND: Self = Self(204);
    /// `ERROR_OBJECT_NOT_FOUND`: no such file or directory.
    pub const OBJECT_NOT_FOUND: Self = Self(205);
    /// `ERROR_OBJECT_TOO_LARGE`: more than the filesystem can hold.
    pub const OBJECT_TOO_LARGE: Self = Self(207);
    /// `ERROR_ACTION_NOT_KNOWN`: the handler does not support the request.
    pub const ACTION_NOT_KNOWN: Self = Self(209);
    /// `ERROR_INVALID_COMPONENT_NAME`: a name in the path is not allowed.
    pub const INVALID_COMPONENT_NAME: Self = Self(210);
    /// `ERROR_INVALID_LOCK`: the lock is not one of this handler's.
    pub const INVALID_LOCK: Self = Self(211);
    /// `ERROR_OBJECT_WRONG_TYPE`: a file where a directory is needed, or the reverse.
    pub const OBJECT_WRONG_TYPE: Self = Self(212);
    /// `ERROR_DISK_WRITE_PROTECTED`: the volume is read-only.
    pub const DISK_WRITE_PROTECTED: Self = Self(214);
    /// `ERROR_DIRECTORY_NOT_EMPTY`: a directory to delete has entries.
    pub const DIRECTORY_NOT_EMPTY: Self = Self(216);
    /// `ERROR_SEEK_ERROR`: a position outside the file.
    pub const SEEK_ERROR: Self = Self(219);
    /// `ERROR_DISK_FULL`: no room left.
    pub const DISK_FULL: Self = Self(221);
    /// `ERROR_DELETE_PROTECTED`: protection bits forbid deleting.
    pub const DELETE_PROTECTED: Self = Self(222);
    /// `ERROR_WRITE_PROTECTED`: protection bits forbid writing.
    pub const WRITE_PROTECTED: Self = Self(223);
    /// `ERROR_READ_PROTECTED`: protection bits forbid reading.
    pub const READ_PROTECTED: Self = Self(224);
    /// `ERROR_NO_MORE_ENTRIES`: the end of a directory listing.
    pub const NO_MORE_ENTRIES: Self = Self(232);
}

/// An AmigaDOS `DateStamp`: days since 1 January 1978, minutes past
/// midnight, and ticks (1/50 second) past the minute.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Date {
    /// Days since 1 January 1978.
    pub days: u32,
    /// Minutes past midnight.
    pub minutes: u32,
    /// Ticks, 50 a second, past the minute.
    pub ticks: u32,
}

/// One file or directory, as `Examine` and directory listings report it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// Name as stored, without a path; at most 107 characters are shown.
    pub name: String,
    /// True for a directory.
    pub directory: bool,
    /// Size in bytes; zero for a directory.
    pub size: u32,
    /// `FIBF_*` protection bits. The low four (RWED) are set to forbid, so
    /// zero allows everything.
    pub protection: u32,
    /// Last change.
    pub date: Date,
    /// File note; at most 79 characters are shown.
    pub comment: String,
}

impl Entry {
    /// A file of `size` bytes.
    pub fn file(name: &str, size: u32, date: Date) -> Self {
        Self { name: name.into(), size, date, ..Self::default() }
    }

    /// A directory.
    pub fn directory(name: &str, date: Date) -> Self {
        Self { name: name.into(), directory: true, date, ..Self::default() }
    }
}

/// How a program opens a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenMode {
    /// `MODE_OLDFILE`: an existing file, shared, for reading.
    Read,
    /// `MODE_NEWFILE`: create, or truncate an existing file; exclusive.
    Write,
    /// `MODE_READWRITE`: an existing file, or a new empty one; shared.
    Update,
}

/// Volume size for `Info` and `ACTION_INFO`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    /// Blocks on the volume; zero is reported as one.
    pub blocks: u32,
    /// Blocks in use.
    pub used: u32,
    /// Bytes per block; zero is reported as 512.
    pub block_size: u32,
    /// False reports the volume write-protected.
    pub writable: bool,
}

impl Default for Info {
    fn default() -> Self { Self { blocks: 1, used: 1, block_size: 512, writable: false } }
}

/// The packet handlers of a DOS handler. Mark the `impl` with
/// `#[amiga_handler]`, which writes the process startup, packet loop,
/// BCPL conversion, locks, seek positions, and shutdown around it.
///
/// Paths are relative to the volume root, components joined by `/`; the
/// root is `""`. AmigaDOS names are case-insensitive: compare them with
/// [`same_name`] or key maps by [`fold_case`]. Methods run one at a time in
/// the handler process and must not use DOS on the handler's own volume.
/// Every method left out answers as its documentation says.
pub trait FileSystem: Sized {
    /// State of one open file. It owns what it holds: the handler keeps it
    /// where the program's end can find it.
    type File: 'static;

    /// Starts the handler with the mount entry's `Startup` string, quotes
    /// removed. An error is the startup packet's answer.
    fn start(startup: &str) -> Result<Self, Error>;

    /// Describes `path`, which exists if this succeeds. Never asked for the
    /// root. Default: `OBJECT_NOT_FOUND`.
    fn examine(&mut self, path: &str) -> Result<Entry, Error> {
        let _ = path;
        Err(Error::OBJECT_NOT_FOUND)
    }

    /// The entries of directory `path` (`""` for the root), in listing
    /// order. Default: an empty directory.
    fn list(&mut self, path: &str) -> Result<Vec<Entry>, Error> {
        let _ = path;
        Ok(Vec::new())
    }

    /// Opens or creates a file. The handler has checked that no exclusive
    /// lock or `Write` open of the same path exists.
    fn open(&mut self, path: &str, mode: OpenMode) -> Result<Self::File, Error>;

    /// Reads from `offset` into `buffer`; zero at the end of the file. The
    /// handler repeats the call until the buffer is full or zero comes back.
    /// Default: `ACTION_NOT_KNOWN`.
    fn read(&mut self, file: &mut Self::File, offset: u32, buffer: &mut [u8]) -> Result<usize, Error> {
        let _ = (file, offset, buffer);
        Err(Error::ACTION_NOT_KNOWN)
    }

    /// Writes `data` at `offset`, extending the file; returns how much was
    /// written. Default: `DISK_WRITE_PROTECTED`.
    fn write(&mut self, file: &mut Self::File, offset: u32, data: &[u8]) -> Result<usize, Error> {
        let _ = (file, offset, data);
        Err(Error::DISK_WRITE_PROTECTED)
    }

    /// Closes a file. Default: nothing to do.
    fn close(&mut self, file: Self::File) -> Result<(), Error> {
        let _ = file;
        Ok(())
    }

    /// Deletes a file or empty directory that nothing has locked or open.
    /// Default: `DISK_WRITE_PROTECTED`.
    fn delete(&mut self, path: &str) -> Result<(), Error> {
        let _ = path;
        Err(Error::DISK_WRITE_PROTECTED)
    }

    /// Renames or moves `from` to `to`. Locks and open files follow it.
    /// Default: `DISK_WRITE_PROTECTED`.
    fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        let _ = (from, to);
        Err(Error::DISK_WRITE_PROTECTED)
    }

    /// Creates directory `path`. Default: `DISK_WRITE_PROTECTED`.
    fn create_dir(&mut self, path: &str) -> Result<(), Error> {
        let _ = path;
        Err(Error::DISK_WRITE_PROTECTED)
    }

    /// Sets `FIBF_*` protection bits. Default: `ACTION_NOT_KNOWN`.
    fn set_protection(&mut self, path: &str, protection: u32) -> Result<(), Error> {
        let _ = (path, protection);
        Err(Error::ACTION_NOT_KNOWN)
    }

    /// Sets the change date. Default: `ACTION_NOT_KNOWN`.
    fn set_date(&mut self, path: &str, date: Date) -> Result<(), Error> {
        let _ = (path, date);
        Err(Error::ACTION_NOT_KNOWN)
    }

    /// Volume size. Default: one block of 512 bytes, in use, read-only.
    fn info(&mut self) -> Info {
        Info::default()
    }
}

/// The longest name a `FileInfoBlock` holds.
pub const MAX_NAME: usize = 107;

/// Resolves `name` from a packet against `base`, the path of the lock it is
/// relative to. Text up to a `:` names the volume and starts at the root;
/// each `/` that does not end a component is one directory up; a trailing
/// `/` is ignored.
pub fn resolve(base: &str, name: &str) -> Result<String, Error> {
    let (mut path, rest) = match name.split_once(':') {
        Some((_, rest)) => (String::new(), rest),
        None => (String::from(base), name),
    };
    let parts: Vec<&str> = rest.split('/').collect();
    for (index, part) in parts.iter().enumerate() {
        if part.is_empty() {
            if index + 1 == parts.len() {
                continue;
            }
            if path.is_empty() {
                return Err(Error::OBJECT_NOT_FOUND);
            }
            path.truncate(path.rfind('/').unwrap_or(0));
        } else if part.contains(':') || part.chars().count() > MAX_NAME {
            return Err(Error::INVALID_COMPONENT_NAME);
        } else {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(part);
        }
    }
    Ok(path)
}

/// The directory that holds `path`, or `None` for the root.
pub fn parent(path: &str) -> Option<&str> {
    if path.is_empty() { None } else { Some(path.rfind('/').map_or("", |cut| &path[..cut])) }
}

/// The last component of `path`.
pub fn file_name(path: &str) -> &str {
    path.rfind('/').map_or(path, |cut| &path[cut + 1..])
}

/// Upper case as AmigaDOS compares names: ASCII and Latin-1 letters.
fn upper(c: char) -> char {
    match c {
        'a'..='z' | '\u{e0}'..='\u{f6}' | '\u{f8}'..='\u{fe}' => char::from_u32(c as u32 - 32).unwrap_or(c),
        _ => c,
    }
}

/// True when two names or paths are equal as AmigaDOS compares them,
/// ignoring the case of ASCII and Latin-1 letters.
pub fn same_name(a: &str, b: &str) -> bool {
    a.chars().map(upper).eq(b.chars().map(upper))
}

/// `name` in the case [`same_name`] compares in, for map keys.
pub fn fold_case(name: &str) -> String {
    name.chars().map(upper).collect()
}

/// True when `path` is `dir` or inside it.
#[cfg_attr(not(target_arch = "m68k"), allow(dead_code))]
pub(crate) fn within(path: &str, dir: &str) -> bool {
    let (path, dir) = (fold_case(path), fold_case(dir));
    dir.is_empty() || path == dir || path.strip_prefix(&dir).is_some_and(|rest| rest.starts_with('/'))
}

/// Decodes AmigaDOS text, which is ISO-8859-1.
pub fn from_latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| char::from(byte)).collect()
}

/// Encodes text as ISO-8859-1; a character outside it becomes `?`.
pub fn to_latin1(text: &str) -> Vec<u8> {
    text.chars().map(|c| u8::try_from(c).unwrap_or(b'?')).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_amigados_paths() {
        assert_eq!(resolve("", "").unwrap(), "");
        assert_eq!(resolve("a/b", "").unwrap(), "a/b");
        assert_eq!(resolve("a/b", "c").unwrap(), "a/b/c");
        assert_eq!(resolve("a/b", "RAM:x/y").unwrap(), "x/y");
        assert_eq!(resolve("a/b", "Vol:").unwrap(), "");
        assert_eq!(resolve("a/b", ":").unwrap(), "");
        assert_eq!(resolve("a/b", "/").unwrap(), "a");
        assert_eq!(resolve("a/b", "//").unwrap(), "");
        assert_eq!(resolve("a/b", "/c").unwrap(), "a/c");
        assert_eq!(resolve("a/b", "c/").unwrap(), "a/b/c");
        assert_eq!(resolve("", "x//y").unwrap(), "y");
        assert_eq!(resolve("", "/"), Err(Error::OBJECT_NOT_FOUND));
        assert_eq!(resolve("a", "///"), Err(Error::OBJECT_NOT_FOUND));
        assert_eq!(resolve("", "a:b:c"), Err(Error::INVALID_COMPONENT_NAME));
        assert_eq!(resolve("", &"n".repeat(108)), Err(Error::INVALID_COMPONENT_NAME));
        assert_eq!(resolve("", &"n".repeat(107)).unwrap().len(), 107);
    }

    #[test]
    fn splits_paths() {
        assert_eq!(parent(""), None);
        assert_eq!(parent("a"), Some(""));
        assert_eq!(parent("a/b/c"), Some("a/b"));
        assert_eq!(file_name("a/b/c"), "c");
        assert_eq!(file_name("a"), "a");
    }

    #[test]
    fn compares_names_like_amigados() {
        assert!(same_name("ReadMe", "README"));
        assert!(same_name("\u{e9}t\u{e9}", "\u{c9}T\u{c9}"));
        assert!(!same_name("\u{f7}", "\u{d7}"));
        assert!(!same_name("a", "ab"));
        assert_eq!(fold_case("Dir/File\u{fe}"), "DIR/FILE\u{de}");
        assert!(within("Dir/x", "dir"));
        assert!(within("dir", "DIR"));
        assert!(!within("dirx", "dir"));
        assert!(within("anything", ""));
    }

    #[test]
    fn latin1_round_trips() {
        let bytes: Vec<u8> = (1..=255).collect();
        assert_eq!(to_latin1(&from_latin1(&bytes)), bytes);
        assert_eq!(to_latin1("a\u{20ac}b"), b"a?b");
    }
}
