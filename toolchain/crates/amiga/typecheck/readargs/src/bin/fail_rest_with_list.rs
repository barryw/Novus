//@ fail: a rest-of-line field cannot be combined with a Vec field
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { files: Vec<String>, #[arg(rest)] text: String }

fn main() {}
