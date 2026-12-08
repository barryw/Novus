//@ fail: help cannot contain a NUL
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
#[arg(help = "a\0b")]
struct Options { file: String }

fn main() {}
