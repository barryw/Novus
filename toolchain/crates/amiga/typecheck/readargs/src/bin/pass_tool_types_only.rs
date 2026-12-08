//@ pass
use amiga::args::{ReadArgs, ToolTypes};

/// Tool types allow what one ReadArgs template cannot: two lists, and a
/// switch that defaults on.
#[derive(ToolTypes)]
struct Settings {
    #[arg(name = "CX_PRIORITY", default = 0)]
    priority: i32,
    #[arg(name = "CX_POPKEY", default = "ctrl alt h")]
    popkey: String,
    #[arg(name = "CX_POPUP", default = true)]
    popup: bool,
    names: Vec<String>,
    sizes: Vec<i32>,
    #[arg(required)]
    must: Vec<String>,
}

fn main() {
    let _: Result<Settings, amiga::args::ArgsError> = Settings::from_icon();
    let _ = Settings::from_tool_types(&["CX_PRIORITY=5"]);
}
