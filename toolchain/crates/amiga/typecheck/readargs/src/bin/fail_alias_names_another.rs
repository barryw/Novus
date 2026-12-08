//@ fail: duplicate argument name `From`
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { from: String, #[arg(alias = "From")] source: String }

fn main() {}
