//@ fail: ReadArgs needs a struct with named fields
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
enum Options { A }

fn main() {}
