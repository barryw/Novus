//@ fail: ToolTypes needs at least one field
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ToolTypes)]
struct Settings {}

fn main() {}
