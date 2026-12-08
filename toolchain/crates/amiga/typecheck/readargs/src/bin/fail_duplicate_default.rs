//@ fail: duplicate `default`
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(default = 1, default = 2)] size: i32 }

fn main() {}
