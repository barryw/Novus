//@ fail: a switch is off unless given; use #[arg(toggle, default = true)]
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(default = true)] quiet: bool }

fn main() {}
