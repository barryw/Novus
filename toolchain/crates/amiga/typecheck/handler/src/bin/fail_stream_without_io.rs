//@ fail: a stream handler (no volume) must implement `read` or `write`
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
}
