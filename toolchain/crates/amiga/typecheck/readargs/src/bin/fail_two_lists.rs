//@ fail: only one Vec field is allowed: ReadArgs takes one /M option
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { files: Vec<String>, sizes: Vec<i32> }

fn main() {}
