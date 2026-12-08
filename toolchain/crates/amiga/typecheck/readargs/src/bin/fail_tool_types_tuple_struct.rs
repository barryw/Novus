//@ fail: ToolTypes needs a struct with named fields
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ToolTypes)]
struct Settings(String);

fn main() {}
