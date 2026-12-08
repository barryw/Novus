//@ pass
use amiga::args::{ReadArgs, ToolTypes};

/// Every `arg` key: /A, /K, /F, /T, aliases, names, defaults and help.
#[derive(ReadArgs, ToolTypes)]
#[arg(help = "FROM: files to copy")]
struct Options {
    #[arg(required)]
    from: Vec<String>,
    #[arg(keyword)]
    to: Option<String>,
    #[arg(alias = "BUF", alias = "B", keyword, default = 4096)]
    buffer: i32,
    #[arg(default = -1)]
    priority: i32,
    #[arg(name = "PUBSCREEN", keyword, default = "Workbench")]
    screen: String,
    #[arg(toggle)]
    wait: bool,
    #[arg(toggle, default = true)]
    clear: bool,
    #[arg(default = false)]
    quiet: bool,
    r#type: Option<String>,
}

#[derive(ReadArgs)]
struct Echo {
    #[arg(keyword)]
    to: Option<String>,
    #[arg(rest)]
    text: String,
}

#[derive(ReadArgs)]
struct Say {
    #[arg(rest)]
    text: Option<String>,
}

fn main() {
    let _ = Options::read_args();
    let _ = Echo::parse_args("TO RAM:x hello world");
    let _ = Say::read_args();
}
