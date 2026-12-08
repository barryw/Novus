//@ fail: a rest-of-line field cannot be a keyword
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(rest, keyword)] text: String }

fn main() {}
