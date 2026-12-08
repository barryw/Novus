//@ fail: default must have the field's type
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(default = true)] title: String }

fn main() {}
