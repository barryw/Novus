//@ fail: unknown `arg` key: expected name, alias, required, keyword, rest, toggle or default
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(short)] size: i32 }

fn main() {}
