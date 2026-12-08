//@ fail: unsupported field type: use String, Option<String>, i32, Option<i32>, bool, Vec<String> or Vec<i32>
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ToolTypes)]
struct Settings { size: f32 }

fn main() {}
