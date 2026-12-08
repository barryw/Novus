//@ fail: a filesystem handler must implement `read`
#![forbid(unsafe_code)]
use amiga::handler::prelude::*;
use amiga::handler::same_name;

struct Hello;

#[amiga_handler(device = "HELLO", volume = "Hello")]
impl FileSystem for Hello {
    type File = u32;

    fn start(_startup: &str) -> Result<Self, Error> {
        Ok(Hello)
    }

    fn examine(&mut self, path: &str) -> Result<Entry, Error> {
        if same_name(path, "hello") { Ok(Entry::file("hello", 5, Date::default())) } else { Err(Error::OBJECT_NOT_FOUND) }
    }

    fn list(&mut self, _path: &str) -> Result<Vec<Entry>, Error> {
        Ok(vec![Entry::file("hello", 5, Date::default())])
    }

    fn open(&mut self, path: &str, mode: OpenMode) -> Result<u32, Error> {
        match mode {
            OpenMode::Read if same_name(path, "hello") => Ok(0),
            OpenMode::Read => Err(Error::OBJECT_NOT_FOUND),
            _ => Err(Error::DISK_WRITE_PROTECTED),
        }
    }}
