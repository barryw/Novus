//@ fail: default must be a string, integer or bool literal
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(default = 1 + 2)] size: i32 }

fn main() {}
