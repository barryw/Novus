//@ fail: only one rest-of-line field is allowed
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(rest)] a: String, #[arg(rest)] b: Option<String> }

fn main() {}
