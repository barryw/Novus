//@ fail: an Option or Vec field has no default
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(default = "x")] files: Vec<String> }

fn main() {}
