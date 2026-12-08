//@ fail: duplicate `required`
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(required, required)] files: Vec<String> }

fn main() {}
