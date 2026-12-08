//@ fail: argument names may use only letters, digits, `_` and `-`
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ToolTypes)]
struct Settings { #[arg(name = "A=B")] value: String }

fn main() {}
