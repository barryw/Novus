//@ fail: `help` belongs on the struct, not a field
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(help = "x")] size: i32 }

fn main() {}
