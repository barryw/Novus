//@ fail: argument names may use only letters, digits, `_` and `-`
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(name = "")] file: String }

fn main() {}
