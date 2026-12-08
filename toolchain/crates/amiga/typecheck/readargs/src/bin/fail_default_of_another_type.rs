//@ fail: default must have the field's type
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(default = "big")] size: i32 }

fn main() {}
