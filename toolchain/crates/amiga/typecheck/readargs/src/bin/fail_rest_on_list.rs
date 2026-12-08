//@ fail: rest applies only to a String or Option<String> field
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(rest)] files: Vec<String> }

fn main() {}
