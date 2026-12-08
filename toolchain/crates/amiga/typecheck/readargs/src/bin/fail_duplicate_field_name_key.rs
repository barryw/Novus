//@ fail: duplicate `name`
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(name = "A", name = "B")] size: i32 }

fn main() {}
