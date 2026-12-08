//@ fail: toggle applies only to a bool field
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(toggle)] title: String }

fn main() {}
