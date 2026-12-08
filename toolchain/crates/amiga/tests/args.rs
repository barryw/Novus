//! The derived templates and tool types, checked on the host.

use amiga::args::{ReadArgs, ToolTypes};

#[derive(Debug, PartialEq, ReadArgs, ToolTypes)]
#[arg(help = "Copies FROM to TO")]
struct Options {
    #[arg(required)]
    from: Vec<String>,
    to: String,
    #[arg(alias = "BUF", keyword, default = 4096)]
    buffer: i32,
    quiet: bool,
    #[arg(toggle, default = true)]
    wait: bool,
    #[arg(name = "PUBSCREEN", keyword)]
    screen: Option<String>,
    #[arg(default = -1)]
    pri: i32,
    #[arg(default = "Copy")]
    title: String,
    count: Option<i32>,
}

#[derive(Debug, PartialEq, ReadArgs)]
struct Command {
    #[arg(keyword)]
    to: Option<String>,
    #[arg(rest)]
    text: Option<String>,
}

#[derive(Debug, PartialEq, ToolTypes)]
struct Lists {
    names: Vec<String>,
    sizes: Vec<i32>,
}

#[test]
fn templates_follow_the_fields() {
    assert_eq!(Options::template(), "FROM/A/M,TO/A,BUF=BUFFER/N/K,QUIET/S,WAIT/T,PUBSCREEN/K,PRI/N,TITLE,COUNT/N");
    assert_eq!(Command::template(), "TO/K,TEXT/F");
    assert_eq!(Options::arg_help(), Some("Copies FROM to TO\n"));
    assert_eq!(Command::arg_help(), None);
}

#[test]
fn icon_gets_the_defaults() {
    assert_eq!(Options::default_tool_types(), ["BUFFER=4096", "QUIET=NO", "WAIT=YES", "PRI=-1", "TITLE=Copy"]);
    assert!(Lists::default_tool_types().is_empty());
}

#[test]
fn tool_types_fill_the_fields() {
    let options = Options::from_tool_types(&["from=a|b", "TO=RAM:", "quiet", "WAIT=no", "PUBSCREEN=Work bench", "COUNT=3"]).unwrap();
    assert_eq!(options, Options {
        from: vec!["a".into(), "b".into()],
        to: "RAM:".into(),
        buffer: 4096,
        quiet: true,
        wait: false,
        screen: Some("Work bench".into()),
        pri: -1,
        title: "Copy".into(),
        count: Some(3),
    });
    // The icon's own defaults read back as they were written.
    let mut defaults = Options::default_tool_types();
    defaults.extend(["FROM=a", "TO=x"]);
    let options = Options::from_tool_types(&defaults).unwrap();
    assert_eq!((options.buffer, options.quiet, options.wait, options.pri, options.title.as_str()), (4096, false, true, -1, "Copy"));
    assert_eq!(Lists::from_tool_types(&["NAMES=ILBM|GIF", "SIZES=1|-2"]).unwrap(), Lists { names: vec!["ILBM".into(), "GIF".into()], sizes: vec![1, -2] });
}

#[test]
fn wrong_tool_types_name_themselves() {
    let missing = Options::from_tool_types(&["TO=x"]).unwrap_err();
    assert_eq!((missing.code(), missing.tool_type()), (116, Some("FROM")));
    let missing = Options::from_tool_types(&["FROM=a"]).unwrap_err();
    assert_eq!((missing.code(), missing.tool_type()), (116, Some("TO")));
    let number = Options::from_tool_types(&["FROM=a", "TO=x", "BUFFER=big"]).unwrap_err();
    assert_eq!((number.code(), number.tool_type()), (115, Some("BUFFER")));
    let switch = Options::from_tool_types(&["FROM=a", "TO=x", "QUIET=maybe"]).unwrap_err();
    assert_eq!((switch.code(), switch.tool_type()), (117, Some("QUIET")));
    let list = Lists::from_tool_types(&["SIZES=1|x"]).unwrap_err();
    assert_eq!((list.code(), list.tool_type()), (115, Some("SIZES")));
}
