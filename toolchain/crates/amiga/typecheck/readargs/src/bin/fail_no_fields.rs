//@ fail: ReadArgs needs at least one field
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options {}

fn main() {}
