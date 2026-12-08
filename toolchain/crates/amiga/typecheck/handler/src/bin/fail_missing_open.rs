//@ fail: not all trait items implemented, missing: `open`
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

    fn read(&mut self, _file: &mut u32, offset: u32, buffer: &mut [u8]) -> Result<usize, Error> {
        let text = &b"hello"[(offset as usize).min(5)..];
        let count = text.len().min(buffer.len());
        buffer[..count].copy_from_slice(&text[..count]);
        Ok(count)
    }
}
