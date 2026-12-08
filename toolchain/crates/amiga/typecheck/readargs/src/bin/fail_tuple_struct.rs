//@ fail: ReadArgs needs a struct with named fields
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options(String);

fn main() {}
