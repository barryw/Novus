//@ fail: unsupported field type: use String, Option<String>, i32, Option<i32>, bool, Vec<String> or Vec<i32>
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options { size: f64 }

fn main() {}
