//@ fail: rest applies only to a String or Option<String> field
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(rest)] size: i32 }

fn main() {}
