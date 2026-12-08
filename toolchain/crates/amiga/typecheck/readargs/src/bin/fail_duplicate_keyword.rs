//@ fail: duplicate `keyword`
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(keyword)] #[arg(keyword)] to: Option<String> }

fn main() {}
