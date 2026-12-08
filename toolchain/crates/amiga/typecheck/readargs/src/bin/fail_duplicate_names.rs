//@ fail: duplicate argument name `to`
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { to: String, #[arg(name = "to")] other: String }

fn main() {}
