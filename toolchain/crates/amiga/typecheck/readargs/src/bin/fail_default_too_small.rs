//@ fail: default must fit an i32
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(default = -3000000000)] size: i32 }

fn main() {}
