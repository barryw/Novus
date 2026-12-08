//@ fail: a bool field is always a keyword; remove `keyword`
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(keyword)] quiet: bool }

fn main() {}
