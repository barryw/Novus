//! Checks `#[derive(ReadArgs)]` and `#[derive(ToolTypes)]` on AmigaOS.
//!
//! Build it with `build.sh --workbench rdargsprobe` and run it from a Shell
//! with its `.info` beside it, and `commodity-stub.info` if that is to be
//! checked too. It copies itself and its icon into `RAM:rd` under names that
//! pick what each copy does: `rdchild` and `rdother` read `Both` with
//! `from_shell_or_icon` (from Workbench they write `RAM:rd/wb-result`),
//! `rdcopy` reads `Copy` from its command line, and `rdicon` reads `Both`
//! from its icon. With workbench.library 44 and Workbench running it also
//! opens `rdchild` as a double-click does. Prints a line per check; exits 20
//! if one fails.

// The checks read the parsed structs through Debug.
#![allow(dead_code)]

use amiga::args::{self, ArgsError, ReadArgs, ToolTypes, ToolTypeList};
use amiga::sys::{dos, exec, exec_base, types as t, wb};
use std::ffi::{CStr, CString};
use std::fmt::Debug;
use std::mem::{size_of, zeroed};
use std::{env, fs, process};

#[derive(Debug, ReadArgs, ToolTypes)]
#[arg(help = "FILES: files to list\nTO: where\n")]
struct Both {
    files: Vec<String>,
    #[arg(keyword)]
    to: Option<String>,
    #[arg(alias = "S", keyword, default = 4096)]
    size: i32,
    quiet: bool,
    #[arg(toggle, default = true)]
    wait: bool,
    #[arg(name = "PUBSCREEN", keyword, default = "Workbench")]
    screen: String,
    #[arg(keyword)]
    pri: Option<i32>,
}

/// A second set of tool types in the same icon, as a commodity with a window declares them.
#[derive(Debug, ToolTypes)]
struct Cx {
    #[arg(name = "CX_PRIORITY", default = -5)]
    priority: i32,
    #[arg(name = "CX_POPKEY", default = "ctrl alt r")]
    popkey: String,
    #[arg(name = "CX_POPUP", default = true)]
    popup: bool,
}

#[derive(Debug, ReadArgs)]
struct Copy {
    #[arg(required)]
    from: Vec<String>,
    to: String,
    all: bool,
    #[arg(alias = "BUF", keyword)]
    buffer: Option<i32>,
    quiet: bool,
}

#[derive(Debug, ReadArgs)]
struct Echo {
    #[arg(keyword)]
    to: Option<String>,
    #[arg(rest)]
    text: Option<String>,
}

#[derive(Debug, ReadArgs)]
struct Sum {
    #[arg(required)]
    values: Vec<i32>,
    #[arg(keyword, default = 10)]
    base: i32,
}

#[derive(Debug, ReadArgs)]
struct Opts {
    name: String,
    count: Option<i32>,
    #[arg(default = 7)]
    level: i32,
    #[arg(default = "x")]
    label: String,
    #[arg(toggle)]
    flag: bool,
    #[arg(toggle, default = true)]
    on: bool,
    sw: bool,
}

#[derive(Debug, ReadArgs)]
struct Keys {
    #[arg(keyword)]
    to: Option<String>,
}

const DIR: &str = "RAM:rd";
const WB_RESULT: &str = "RAM:rd/wb-result";
const DEFAULTS: &str = "Both { files: [], to: None, size: 4096, quiet: false, wait: true, screen: \"Workbench\", pri: None }";

/// A parse result as the checks compare it: the value, or the error code.
fn shown<T: Debug>(result: Result<T, ArgsError>) -> String {
    match result {
        Ok(value) => format!("{value:?}"),
        Err(error) => format!("error {}", error.code()),
    }
}

/// What a child prints: the value, or the error code and its text.
fn printed<T: Debug>(result: &Result<T, ArgsError>) -> String {
    match result {
        Ok(value) => format!("{value:?}"),
        Err(error) => format!("error {}: {error}", error.code()),
    }
}

fn child(name: &str) {
    let result = match name {
        "rdcopy" => {
            let result = Copy::read_args();
            println!("{}", printed(&result));
            result.is_ok()
        }
        "rdicon" => {
            let result = Both::from_icon();
            println!("{}", printed(&result));
            result.is_ok()
        }
        _ if amiga::started_from_workbench() => {
            let both = args::from_shell_or_icon::<Both>();
            let report = format!("{}\n{}\n", printed(&both), printed(&Copy::read_args()));
            fs::write(WB_RESULT, report).is_ok()
        }
        _ => {
            let result = args::from_shell_or_icon::<Both>();
            println!("{}", printed(&result));
            result.is_ok()
        }
    };
    process::exit(if result { 0 } else { 10 });
}

struct Checks {
    run: u32,
    failed: u32,
}

impl Checks {
    fn check(&mut self, name: &str, actual: &str, expected: &str) {
        self.run += 1;
        if actual == expected {
            println!("ok   {name}");
        } else {
            self.failed += 1;
            println!("FAIL {name}\n     got      {actual:?}\n     expected {expected:?}");
        }
    }

    fn that(&mut self, name: &str, passed: bool, detail: &str) {
        self.check(name, if passed { "yes" } else { detail }, "yes");
    }
}

fn c_string(text: &str) -> CString {
    CString::new(text).expect("no NUL in probe strings")
}

fn tag(id: u32, data: u32) -> t::TagItem {
    t::TagItem { ti_Tag: id, ti_Data: data }
}

/// Runs a Shell command with `input` as its input stream; its exit code and output.
fn shell(dos: dos::Base, command: &str, input: &str) -> (i32, String) {
    fs::write("RAM:rd/in", input).expect("write input");
    let command = c_string(command);
    // SAFETY: the names are NUL-terminated, the tags end with TAG_DONE, and each handle is closed once.
    let code = unsafe {
        let input = dos::Open(dos, c"RAM:rd/in".as_ptr().cast(), t::MODE_OLDFILE as t::LONG);
        let output = dos::Open(dos, c"RAM:rd/out".as_ptr().cast(), t::MODE_NEWFILE as t::LONG);
        let tags = [tag(t::SYS_Input, input.0 as u32), tag(t::SYS_Output, output.0 as u32), tag(t::TAG_DONE, 0)];
        let code = dos::SystemTagList(dos, command.as_ptr().cast(), tags.as_ptr());
        dos::Close(dos, input);
        dos::Close(dos, output);
        code
    };
    (code, fs::read_to_string("RAM:rd/out").unwrap_or_default())
}

/// Starts `program` in `RAM:rd` with the message Workbench sends, naming
/// `name` as the program's icon, and waits for its reply.
fn start_from_workbench(dos: dos::Base, program: &str, name: &str) -> Result<(), String> {
    let directory = c_string(DIR);
    let program = c_string(program);
    let name = c_string(name);
    // The current directory is changed only through the SDK, which puts it
    // back however the probe ends: it runs in the Shell's process.
    let library = amiga::sys::Dos::open(37).map_err(|error| error.to_string())?;
    // SAFETY: every pointer stays live until the reply arrives. The program
    // replies under Forbid, so its segment is not running when it is unloaded.
    // The lock is borrowed while it is current and released below.
    unsafe {
        let lock = dos::Lock(dos, directory.as_ptr().cast(), t::SHARED_LOCK);
        if lock.is_null() {
            return Err(String::from("cannot lock RAM:rd"));
        }
        let segment = library
            .CurrentDir(&dos::Lock::borrowed(&library, lock), || dos::LoadSeg(dos, program.as_ptr().cast()))
            .unwrap_or(t::BPTR::NULL);
        let reply = exec::CreateMsgPort(exec_base());
        let tags = [
            tag(t::NP_Seglist, segment.0 as u32),
            tag(t::NP_FreeSeglist, 0),
            tag(t::NP_Name, program.as_ptr() as u32),
            tag(t::NP_StackSize, 8192),
            tag(t::NP_Cli, 0),
            tag(t::NP_Input, 0),
            tag(t::NP_CloseInput, 0),
            tag(t::NP_Output, 0),
            tag(t::NP_CloseOutput, 0),
            tag(t::NP_CurrentDir, 0),
            tag(t::NP_HomeDir, 0),
            tag(t::TAG_DONE, 0),
        ];
        let child = if segment.is_null() || reply.is_null() { core::ptr::null_mut() } else { dos::CreateNewProc(dos, tags.as_ptr()) };
        if child.is_null() {
            if !reply.is_null() {
                exec::DeleteMsgPort(exec_base(), reply);
            }
            if !segment.is_null() {
                dos::UnLoadSeg(dos, segment);
            }
            dos::UnLock(dos, lock);
            return Err(String::from("cannot start the program"));
        }
        let mut arguments = [t::WBArg { wa_Lock: lock, wa_Name: name.as_ptr() as t::STRPTR }];
        let mut startup: t::WBStartup = zeroed();
        startup.sm_Message.mn_Node.ln_Type = t::NT_MESSAGE as t::UBYTE;
        startup.sm_Message.mn_ReplyPort = reply;
        startup.sm_Message.mn_Length = size_of::<t::WBStartup>() as t::UWORD;
        startup.sm_Process = &raw mut (*child).pr_MsgPort;
        startup.sm_Segment = segment;
        startup.sm_NumArgs = arguments.len() as t::LONG;
        startup.sm_ArgList = arguments.as_mut_ptr();
        exec::PutMsg(exec_base(), startup.sm_Process, (&raw mut startup).cast());
        exec::WaitPort(exec_base(), reply);
        exec::GetMsg(exec_base(), reply);
        exec::DeleteMsgPort(exec_base(), reply);
        dos::UnLoadSeg(dos, segment);
        dos::UnLock(dos, lock);
    }
    Ok(())
}

/// Sets an icon's tool types and writes it as `target`'s icon.
fn put_tool_types(icon: &amiga::sys::Icon, source: &CStr, target: &CStr, entries: &[&CStr]) -> Result<(), String> {
    let mut object = icon.GetDiskObject(source).ok_or("cannot read the icon")?;
    if !object.set_do_ToolTypes(entries) {
        return Err(String::from("cannot set tool types"));
    }
    icon.PutDiskObject(target, &object).map_err(|error| format!("cannot write the icon: {error}"))
}

fn tool_types(icon: &amiga::sys::Icon, name: &CStr) -> Option<Vec<String>> {
    let object = icon.GetDiskObject(name)?;
    Some(object.do_ToolTypes().map(|entry| entry.to_string_lossy().into_owned()).collect())
}

fn parse_cases(checks: &mut Checks) {
    let copy = |rest: &str| format!("Copy {{ {rest} }}");
    let cases: Vec<(&str, String, String)> = vec![
        ("Copy", String::from("a b c d"), copy("from: [\"a\", \"b\", \"c\"], to: \"d\", all: false, buffer: None, quiet: false")),
        ("Copy", String::from("a TO d ALL"), copy("from: [\"a\"], to: \"d\", all: true, buffer: None, quiet: false")),
        ("Copy", String::from("a b BUF 512 QUIET"), copy("from: [\"a\"], to: \"b\", all: false, buffer: Some(512), quiet: true")),
        ("Copy", String::from("BUFFER=64 x y"), copy("from: [\"x\"], to: \"y\", all: false, buffer: Some(64), quiet: false")),
        ("Copy", String::from(""), String::from("error 116")),
        ("Copy", String::from("a"), String::from("error 116")),
        ("Copy", String::from("a b BUF x"), String::from("error 115")),
        ("Copy", String::from("a b BUF"), String::from("error 117")),
        ("Copy", String::from("\"two words\" \"q*\"x*N\""), copy("from: [\"two words\"], to: \"q\\\"x\\n\", all: false, buffer: None, quiet: false")),
        ("Copy", String::from("? x"), copy("from: [\"?\"], to: \"x\", all: false, buffer: None, quiet: false")),
        ("Copy", String::from("caf\u{e9} b"), copy("from: [\"caf\u{e9}\"], to: \"b\", all: false, buffer: None, quiet: false")),
        ("Copy", String::from("a \u{263a}"), copy("from: [\"a\"], to: \"?\", all: false, buffer: None, quiet: false")),
        ("Echo", String::from("TO RAM:x hello world FOO=1"), String::from("Echo { to: Some(\"RAM:x\"), text: Some(\"hello world FOO=1\") }")),
        ("Echo", String::from(""), String::from("Echo { to: None, text: None }")),
        ("Echo", String::from("just text"), String::from("Echo { to: None, text: Some(\"just text\") }")),
        ("Sum", String::from("1 -2 3"), String::from("Sum { values: [1, -2, 3], base: 10 }")),
        ("Sum", String::from("1 x"), String::from("error 115")),
        ("Sum", String::from("BASE 16 255"), String::from("Sum { values: [255], base: 16 }")),
        ("Sum", String::from(""), String::from("error 116")),
        ("Sum", String::from("1 +2"), String::from("error 115")),
        ("Opts", String::from("n"), String::from("Opts { name: \"n\", count: None, level: 7, label: \"x\", flag: false, on: true, sw: false }")),
        ("Opts", String::from("n 3 9 lbl FLAG ON ON OFF SW"), String::from("Opts { name: \"n\", count: Some(3), level: 9, label: \"lbl\", flag: true, on: false, sw: true }")),
        ("Opts", String::from("n FLAG"), String::from("error 117")),
        ("Opts", String::from("n FLAG maybe"), String::from("error 117")),
        ("Opts", String::from("n 1 2 3 4"), String::from("error 118")),
        ("Opts", String::from("n ON=yes flag=no"), String::from("Opts { name: \"n\", count: None, level: 7, label: \"x\", flag: false, on: true, sw: false }")),
        ("Keys", String::from("BOGUS=1"), String::from("error 118")),
        ("Keys", String::from("to=x"), String::from("Keys { to: Some(\"x\") }")),
        ("Keys", String::from("TO"), String::from("error 117")),
    ];
    let parse = |kind: &str, line: &str| match kind {
        "Copy" => shown(Copy::parse_args(line)),
        "Echo" => shown(Echo::parse_args(line)),
        "Sum" => shown(Sum::parse_args(line)),
        "Opts" => shown(Opts::parse_args(line)),
        _ => shown(Keys::parse_args(line)),
    };
    for (kind, line, expected) in &cases {
        checks.check(&format!("parse {kind} {line:?}"), &parse(kind, line), expected);
    }
    // Every case again, many times: DOS memory must come back.
    let free = || unsafe { exec::AvailMem(exec_base(), t::MEMF_ANY) } as i64;
    for (kind, line, _) in &cases {
        parse(kind, line);
    }
    let before = free();
    for _ in 0..40 {
        for (kind, line, _) in &cases {
            parse(kind, line);
        }
    }
    let lost = before - free();
    checks.that(&format!("memory after {} parses", 40 * cases.len()), lost.abs() < 1024, &format!("{lost} bytes lost"));
}

fn main() {
    let program = env::args().next().unwrap_or_default();
    let name = program.rsplit([':', '/']).next().unwrap_or_default().to_owned();
    if matches!(name.as_str(), "rdchild" | "rdother" | "rdcopy" | "rdicon") {
        child(&name);
    }

    let mut checks = Checks { run: 0, failed: 0 };
    // SAFETY: opened here and closed at the end.
    let dos = unsafe { exec::OpenLibrary(exec_base(), dos::NAME.as_ptr().cast(), 37) } as dos::Base;
    checks.check("template Both", &Both::template(), "FILES/M,TO/K,S=SIZE/N/K,QUIET/S,WAIT/T,PUBSCREEN/K,PRI/N/K");
    checks.check("template Copy", &Copy::template(), "FROM/A/M,TO/A,ALL/S,BUF=BUFFER/N/K,QUIET/S");
    parse_cases(&mut checks);

    let missing = Copy::parse_args("").unwrap_err();
    checks.check("fault text 116", &missing.to_string(), "required argument missing");
    for (kind, line) in [("Copy", "a b BUF x"), ("Copy", "a b BUF"), ("Keys", "BOGUS=1")] {
        let error = if kind == "Copy" { Copy::parse_args(line).unwrap_err() } else { Keys::parse_args(line).unwrap_err() };
        println!("     text of {}: {error}", error.code());
    }
    let tool_error = Both::from_tool_types(&["SIZE=12x"]).unwrap_err();
    println!("     text of tool type error: {tool_error}");
    checks.that("tool type error names SIZE", tool_error.to_string().starts_with("SIZE: "), &tool_error.to_string());

    // The copies, each with the icon the build made.
    let _ = fs::create_dir(DIR);
    let icon_path = format!("{program}.info");
    let copied = fs::copy(&program, "RAM:rd/rdchild").and_then(|_| fs::copy(&program, "RAM:rd/rdcopy")).and_then(|_| fs::copy(&program, "RAM:rd/rdicon"))
        .and_then(|_| fs::copy(&icon_path, "RAM:rd/rdchild.info")).and_then(|_| fs::copy(&icon_path, "RAM:rd/rdicon.info"));
    checks.that("copies and icons in RAM:rd", copied.is_ok(), &format!("{copied:?} for {program}"));

    let both = |rest: &str| format!("Both {{ {rest} }}\n");
    let shell_cases = [
        ("rdchild a \"b c\" TO RAM:x SIZE 64 QUIET WAIT NO PUBSCREEN=Mine PRI -3", "", 0,
            both("files: [\"a\", \"b c\"], to: Some(\"RAM:x\"), size: 64, quiet: true, wait: false, screen: \"Mine\", pri: Some(-3)")),
        ("rdchild", "", 0, format!("{DEFAULTS}\n")),
        ("rdchild S 5 x", "", 0, both("files: [\"x\"], to: None, size: 5, quiet: false, wait: true, screen: \"Workbench\", pri: None")),
        ("rdchild \"q*\"x\" *\"y", "", 0, both("files: [\"q\\\"x\", \"*\\\"y\"], to: None, size: 4096, quiet: false, wait: true, screen: \"Workbench\", pri: None")),
        ("rdchild ?", "f1 QUIET\n", 0,
            format!("{}: {}", Both::template(), both("files: [\"f1\"], to: None, size: 4096, quiet: true, wait: true, screen: \"Workbench\", pri: None"))),
        ("rdchild ?", "?\nf2\n", 0,
            format!("{}: FILES: files to list\nTO: where\n: {}", Both::template(), both("files: [\"f2\"], to: None, size: 4096, quiet: false, wait: true, screen: \"Workbench\", pri: None"))),
        ("rdchild ?", "", 0, format!("{}: {DEFAULTS}\n", Both::template())),
        ("rdcopy a b c d", "", 0, String::from("Copy { from: [\"a\", \"b\", \"c\"], to: \"d\", all: false, buffer: None, quiet: false }\n")),
        ("rdcopy \"two words\" \"q*\"x\"", "", 0, String::from("Copy { from: [\"two words\"], to: \"q\\\"x\", all: false, buffer: None, quiet: false }\n")),
    ];
    for (command, input, code, expected) in &shell_cases {
        let (actual_code, output) = shell(dos, &format!("RAM:rd/{command}"), input);
        checks.check(&format!("shell {command:?} <{input:?}"), &format!("{actual_code} {output}"), &format!("{code} {expected}"));
    }
    // Errors print the code and Fault's text; only the code is fixed across versions and locales.
    for (command, expected) in [("rdchild SIZE=abc", "10 error 115: "), ("rdchild TO", "10 error 117: "), ("rdchild WAIT maybe", "10 error 117: "), ("rdcopy", "10 error 116: "), ("rdcopy a b BUF x", "10 error 115: ")] {
        let (code, output) = shell(dos, &format!("RAM:rd/{command}"), "");
        let actual = format!("{code} {output}");
        checks.that(&format!("shell {command:?} fails"), actual.starts_with(expected) && actual.len() > expected.len() + 1, &actual);
    }

    match amiga::sys::dos::without_requesters(|| amiga::sys::Icon::open(37)) {
        // A Kickstart 3.2 ROM-only boot: icon.library is on disk there.
        Err(error) => {
            println!("skip icon checks: {error}");
            checks.check("defaults without icon.library", &shown(Both::from_icon()), DEFAULTS);
        }
        Ok(icon) => {
            let mut defaults: Vec<String> = Both::default_tool_types().iter().chain(&Cx::default_tool_types()).map(|entry| String::from(*entry)).collect();
            checks.check("defaults", &format!("{defaults:?}"),
                "[\"SIZE=4096\", \"QUIET=NO\", \"WAIT=YES\", \"PUBSCREEN=Workbench\", \"CX_PRIORITY=-5\", \"CX_POPKEY=ctrl alt r\", \"CX_POPUP=YES\"]");
            // Both structs' lists, in the order the linker placed them.
            let mut written = tool_types(&icon, c"RAM:rd/rdchild");
            if let Some(written) = written.as_mut() {
                written.sort();
            }
            defaults.sort();
            checks.check("icon tool types", &format!("{written:?}"), &format!("{:?}", Some(defaults)));
            checks.check("Cx from icon", &shown(Cx::from_icon()), "Cx { priority: -5, popkey: \"ctrl alt r\", popup: true }");
            if let Some(object) = icon.GetDiskObject(c"RAM:rd/rdchild") {
                checks.check("icon is a tool", &object.do_Type().to_string(), &t::WBTOOL.to_string());
                let found = |name: &CStr| icon.FindToolType(&object, name).map(|value| value.to_string_lossy().into_owned());
                checks.check("FindToolType size", &format!("{:?} {:?} {:?}", found(c"SIZE"), found(c"size"), found(c"FILES")), "Some(\"4096\") Some(\"4096\") None");
            }
            // FindToolType and the derive's lookup agree on awkward entries.
            let entries = [c"(WIDTH=1)", c"width=640", c"WIDTH=2", c"DONOTWAIT", c"PubScreen=My Screen", c"X =1", c" Y=2", c"Z= 3", c"W  =4", c"V\t=5", c"U = 6 ", c"T", c"S=", c"EMPTY=", c"FILETYPE=ILBM|GIF"];
            match put_tool_types(&icon, c"RAM:rd/rdchild", c"RAM:rd/rdtest", &entries) {
                Err(error) => checks.that("awkward icon", false, &error),
                Ok(()) => {
                    let object = icon.GetDiskObject(c"RAM:rd/rdtest");
                    let written: Vec<&str> = entries.iter().map(|entry| entry.to_str().unwrap_or_default()).collect();
                    let list = ToolTypeList::new(&written);
                    // SAFETY: the name is NUL-terminated; the base is read while open and closed once.
                    let version = unsafe {
                        let library = exec::OpenLibrary(exec_base(), c"icon.library".as_ptr().cast(), 0);
                        let version = if library.is_null() { 0 } else { (*library).lib_Version };
                        if !library.is_null() {
                            exec::CloseLibrary(exec_base(), library);
                        }
                        version
                    };
                    println!("     icon.library version {version}");
                    for name in [c"WIDTH", c"donotwait", c"PUBSCREEN", c"X", c"Y", c"Z", c"W", c"V", c"U", c"T", c"S", c"X ", c"WID", c"EMPTY", c"(WIDTH", c"MISSING"] {
                        let os = object.as_ref().and_then(|object| icon.FindToolType(object, name)).map(|value| value.to_string_lossy().into_owned());
                        let ours = list.find(name.to_str().unwrap_or_default()).map(String::from);
                        // The derive follows version 47, which ignores spaces around names and before values.
                        let spaced = [c"X", c"Y", c"Z", c"W", c"U", c"X "].contains(&name);
                        if version < 47 && spaced {
                            println!("     FindToolType {name:?}: {os:?} here, {ours:?} from the derive");
                        } else {
                            checks.check(&format!("FindToolType {name:?}"), &format!("{ours:?}"), &format!("{os:?}"));
                        }
                    }
                    let matched = [c"ilbm", c"GIF", c"jpeg"].map(|value| icon.MatchToolValue(c"ILBM|GIF", value));
                    checks.check("MatchToolValue", &format!("{matched:?} {:?}", list.strings("FILETYPE")), "[true, true, false] [\"ILBM\", \"GIF\"]");
                }
            }

            // From a Shell, the icon beside the program.
            let (code, output) = shell(dos, "RAM:rd/rdicon", "");
            checks.check("icon from Shell", &format!("{code} {output}"), &format!("0 {DEFAULTS}\n"));
            let changed = [c"size=800", c"(QUIET=YES)", c"WAIT=off", c"PUBSCREEN=Other screen", c"FILES=a|b", c"PRI=-2", c"TO=RAM:"];
            let written = put_tool_types(&icon, c"RAM:rd/rdicon", c"RAM:rd/rdicon", &changed);
            let (code, output) = shell(dos, "RAM:rd/rdicon", "");
            checks.check("edited icon from Shell", &format!("{written:?} {code} {output}"),
                &format!("Ok(()) 0 {}", both("files: [\"a\", \"b\"], to: Some(\"RAM:\"), size: 800, quiet: false, wait: false, screen: \"Other screen\", pri: Some(-2)")));
            let _ = put_tool_types(&icon, c"RAM:rd/rdicon", c"RAM:rd/rdicon", &[c"SIZE=12x"]);
            let (code, output) = shell(dos, "RAM:rd/rdicon", "");
            checks.that("bad icon value from Shell", code == 10 && output.starts_with("error 115: SIZE: "), &format!("{code} {output}"));
            let _ = icon.DeleteDiskObject(c"RAM:rd/rdicon");
            let (code, output) = shell(dos, "RAM:rd/rdicon", "");
            checks.check("no icon from Shell", &format!("{code} {output}"), &format!("0 {DEFAULTS}\n"));

            // From Workbench, the icon in the startup message.
            let missing = "error 116: required argument missing";
            let _ = fs::remove_file(WB_RESULT);
            let started = start_from_workbench(dos, "rdchild", "rdchild");
            checks.check("Workbench start", &format!("{started:?} {}", fs::read_to_string(WB_RESULT).unwrap_or_default()), &format!("Ok(()) {DEFAULTS}\n{missing}\n"));
            let other = put_tool_types(&icon, c"RAM:rd/rdchild", c"RAM:rd/rdother", &[c"SIZE=1", c"QUIET"]);
            let _ = fs::remove_file(WB_RESULT);
            let started = start_from_workbench(dos, "rdchild", "rdother");
            checks.check("Workbench start reads its argument's icon", &format!("{other:?} {started:?} {}", fs::read_to_string(WB_RESULT).unwrap_or_default()),
                &format!("Ok(()) Ok(()) {}{missing}\n", both("files: [], to: None, size: 1, quiet: true, wait: true, screen: \"Workbench\", pri: None")));

            // A double-click, through a running Workbench.
            let _ = fs::remove_file(WB_RESULT);
            // SAFETY: the name is NUL-terminated, NULL tags are allowed, and the library is closed once.
            let opened = unsafe {
                let library = exec::OpenLibrary(exec_base(), wb::NAME.as_ptr().cast(), 44);
                if library.is_null() {
                    None
                } else {
                    let mut opened = false;
                    // Workbench may still be starting.
                    for _ in 0..20 {
                        opened = wb::OpenWorkbenchObjectA(library as wb::Base, c"RAM:rd/rdchild".as_ptr().cast(), core::ptr::null()) != 0;
                        if opened {
                            break;
                        }
                        dos::Delay(dos, 25);
                    }
                    exec::CloseLibrary(exec_base(), library);
                    Some(opened)
                }
            };
            match opened {
                None => println!("skip double-click: no workbench.library 44"),
                Some(opened) => {
                    let mut report = String::new();
                    for _ in 0..40 {
                        report = fs::read_to_string(WB_RESULT).unwrap_or_default();
                        if report.ends_with('\n') && report.lines().count() == 2 {
                            break;
                        }
                        // SAFETY: dos is open.
                        unsafe { dos::Delay(dos, 25) };
                    }
                    checks.check("double-click", &format!("{opened} {report}"), &format!("true {DEFAULTS}\n{missing}\n"));
                }
            }

            // A commodity's icon, when the run supplies one.
            let commodity = format!("{}commodity-stub", &program[..program.len() - name.len()]);
            if fs::metadata(format!("{commodity}.info")).is_ok() {
                checks.check("commodity icon", &format!("{:?}", tool_types(&icon, &c_string(&commodity))), "Some([\"CX_PRIORITY=0\"])");
            }
        }
    }

    // SAFETY: opened above and no longer used.
    unsafe { exec::CloseLibrary(exec_base(), dos.cast()) };
    if checks.failed == 0 {
        println!("PASS {} checks", checks.run);
    } else {
        println!("FAIL {} of {} checks", checks.failed, checks.run);
        process::exit(20);
    }
}
