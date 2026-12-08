//@ fail: a required field has no default
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(required, default = 1)] size: i32 }

fn main() {}
