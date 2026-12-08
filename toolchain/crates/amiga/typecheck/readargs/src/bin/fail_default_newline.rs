//@ fail: default cannot contain a NUL or a newline
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(default = "a\nb")] title: String }

fn main() {}
