//@ fail: unknown `arg` key on the struct: expected help
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
#[arg(version = "1")]
struct Options { file: String }

fn main() {}
