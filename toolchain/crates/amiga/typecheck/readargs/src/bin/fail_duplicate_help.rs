//@ fail: duplicate `help`
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
#[arg(help = "a", help = "b")]
struct Options { file: String }

fn main() {}
