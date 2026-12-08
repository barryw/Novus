//@ fail: an Option or bool field cannot be required
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { #[arg(required)] title: Option<String> }

fn main() {}
