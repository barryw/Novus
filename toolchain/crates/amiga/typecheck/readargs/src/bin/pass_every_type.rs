//@ pass
use amiga::args::{ReadArgs, ToolTypes};

/// Every field type, read from a Shell and from an icon.
#[derive(ReadArgs, ToolTypes)]
struct Options {
    name: String,
    title: Option<String>,
    size: i32,
    count: Option<i32>,
    quiet: bool,
    files: Vec<String>,
}

#[derive(ReadArgs, ToolTypes)]
struct Numbers {
    values: Vec<i32>,
}

fn main() {
    let options: Result<Options, amiga::args::ArgsError> = amiga::args::from_shell_or_icon();
    if let Ok(Options { name, title, size, count, quiet, files }) = options {
        let _: (String, Option<String>, i32, Option<i32>, bool, Vec<String>) = (name, title, size, count, quiet, files);
    }
    let _: Result<Numbers, _> = Numbers::parse_args("1 2 3");
    let _: Result<Numbers, _> = Numbers::from_icon();
    let _: String = Options::template();
    let _: Vec<&'static str> = Numbers::default_tool_types();
}
