//! A stream handler: text written to `UPPER:name` reads back from
//! `UPPER:name` in capitals, until the next write. `Echo >UPPER:x hello`
//! then `Type UPPER:x` prints `HELLO`.
#![forbid(unsafe_code)]

use amiga::handler::fold_case;
use amiga::handler::prelude::*;
use std::collections::BTreeMap;

/// Texts by stream name in [`fold_case`] form.
struct Upper {
    texts: BTreeMap<String, Vec<u8>>,
}

/// An open stream: its name, and whether it is being written.
struct Stream {
    name: String,
    writing: bool,
}

#[amiga_handler(device = "UPPER")]
impl FileSystem for Upper {
    type File = Stream;

    fn start(_startup: &str) -> Result<Self, Error> {
        Ok(Upper { texts: BTreeMap::new() })
    }

    fn open(&mut self, name: &str, mode: OpenMode) -> Result<Stream, Error> {
        let name = fold_case(name);
        let writing = mode != OpenMode::Read;
        if writing {
            self.texts.insert(name.clone(), Vec::new());
        } else if !self.texts.contains_key(&name) {
            return Err(Error::OBJECT_NOT_FOUND);
        }
        Ok(Stream { name, writing })
    }

    fn read(&mut self, file: &mut Stream, offset: u32, buffer: &mut [u8]) -> Result<usize, Error> {
        let text = self.texts.get(&file.name).ok_or(Error::OBJECT_NOT_FOUND)?;
        let rest = text.get(offset as usize..).unwrap_or_default();
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    }

    fn write(&mut self, file: &mut Stream, _offset: u32, data: &[u8]) -> Result<usize, Error> {
        if !file.writing {
            return Err(Error::WRITE_PROTECTED);
        }
        let text = self.texts.get_mut(&file.name).ok_or(Error::OBJECT_NOT_FOUND)?;
        text.extend(data.iter().map(u8::to_ascii_uppercase));
        Ok(data.len())
    }
}
