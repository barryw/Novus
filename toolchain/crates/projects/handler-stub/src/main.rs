//! A read-only DOS filesystem with one file. `#[amiga_handler]` writes the
//! startup, packet loop, locks, and shutdown; the build writes the mount file.
#![forbid(unsafe_code)]

use amiga::handler::prelude::*;
use amiga::handler::same_name;

const NAME: &str = "ReadMe";
const TEXT: &[u8] = b"Written in Rust by handler-stub.\n";

struct Stub {
    date: Date,
}

// The device is the package name in capitals unless `device = "NAME"` says.
#[amiga_handler(volume = "Stub")]
impl FileSystem for Stub {
    /// Nothing to keep per open file: there is only one.
    type File = ();

    fn start(_startup: &str) -> Result<Self, Error> {
        Ok(Stub { date: Date::now() })
    }

    fn examine(&mut self, path: &str) -> Result<Entry, Error> {
        if same_name(path, NAME) {
            Ok(Entry::file(NAME, TEXT.len() as u32, self.date))
        } else {
            Err(Error::OBJECT_NOT_FOUND)
        }
    }

    fn list(&mut self, _path: &str) -> Result<Vec<Entry>, Error> {
        Ok(vec![Entry::file(NAME, TEXT.len() as u32, self.date)])
    }

    fn open(&mut self, path: &str, mode: OpenMode) -> Result<(), Error> {
        match mode {
            OpenMode::Read if same_name(path, NAME) => Ok(()),
            OpenMode::Read => Err(Error::OBJECT_NOT_FOUND),
            _ => Err(Error::DISK_WRITE_PROTECTED),
        }
    }

    fn read(&mut self, _file: &mut (), offset: u32, buffer: &mut [u8]) -> Result<usize, Error> {
        let rest = TEXT.get(offset as usize..).unwrap_or_default();
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    }
}
