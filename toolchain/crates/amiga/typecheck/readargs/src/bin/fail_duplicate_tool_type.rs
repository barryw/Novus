//@ fail: duplicate argument name `Size`
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ToolTypes)]
struct Settings { size: i32, #[arg(name = "Size")] other: i32 }

fn main() {}
