//@ pass
use amiga::args::{ReadArgs, ToolTypes};

use amiga::prelude::*;

#[derive(ReadArgs)]
struct Options {
    file: String,
}

fn main() {
    if let Ok(options) = Options::read_args() {
        let _: String = options.file;
    }
}
