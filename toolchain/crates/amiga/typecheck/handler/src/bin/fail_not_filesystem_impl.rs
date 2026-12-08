//@ fail: #[amiga_handler] goes on `impl FileSystem for Type`
#![forbid(unsafe_code)]
use amiga::handler::prelude::*;
use amiga::handler::same_name;

struct Hello;

#[amiga_handler(device = "HELLO")]
impl Hello {
    fn new() -> Self { Hello }
}
