//@ fail: an Option or Vec field has no default
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(default = "x")] title: Option<String> }

fn main() {}
