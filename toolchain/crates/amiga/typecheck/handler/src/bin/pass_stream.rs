//@ pass
#![forbid(unsafe_code)]
use amiga::handler::prelude::*;
use amiga::handler::same_name;

struct Hello;

#[amiga_handler(device = "NULL")]
impl FileSystem for Hello {
    type File = ();

    fn start(_startup: &str) -> Result<Self, Error> {
        Ok(Hello)
    }

    fn open(&mut self, _name: &str, _mode: OpenMode) -> Result<(), Error> {
        Ok(())
    }

    fn write(&mut self, _file: &mut (), _offset: u32, data: &[u8]) -> Result<usize, Error> {
        Ok(data.len())
    }
}
