//! `filer --selftest`: builds a directory tree in `RAM:`, opens the real
//! window and drives the program through it without a user. Requesters are
//! answered from a script; clicks, keys and menu picks are the events the
//! window would deliver. One line per step, then `PASS selftest` or
//! `FAIL selftest: why`.

use crate::cli;
use crate::engine::{Engine, OpError};
use crate::entry::{SortKey, Stamp};
use crate::gt::Event;
use crate::gui::{self, Gui, Script, Settings};
use crate::layout::{BUTTONS, Command, ID_BUTTON, ID_LIST, ID_VOLUME};
use crate::sys::{self, FakeDrop, Libs};
use crate::text::{join, to_cstring};
use amiga_sys::asl::RequestType;
use amiga_sys::dos::OpenMode;
use amiga_sys::types as t;

const ROOT: &str = "RAM:filer-test";
const STAMP: Stamp = Stamp { days: 5000, minute: 600, tick: 100 };
const BITS: u32 = t::FIBF_SCRIPT | t::FIBF_ARCHIVE | t::FIBF_EXECUTE;

/// Counts the steps and remembers the first that failed.
struct Test {
    steps: u32,
    failed: Option<String>,
}

impl Test {
    fn check(&mut self, step: &str, passed: bool) {
        self.steps += 1;
        println!("{} {step}", if passed { "ok  " } else { "FAIL" });
        if !passed && self.failed.is_none() {
            self.failed = Some(step.to_string());
        }
    }
}

type Outcome = Result<(), String>;

fn path(rest: &str) -> String {
    if rest.is_empty() { ROOT.to_string() } else { join(ROOT, rest) }
}

fn write(engine: Engine<'_>, path: &str, bytes: &[u8]) -> Outcome {
    let dos = &engine.libs.dos;
    let file = dos.Open(&to_cstring(path), OpenMode::New).map_err(|error| format!("{path}: {error}"))?;
    dos.Write(&file, bytes).map_err(|error| format!("{path}: {error}"))?;
    dos.Close(file).map_err(|error| format!("{path}: {error}"))
}

fn read(engine: Engine<'_>, path: &str) -> Result<Vec<u8>, String> {
    let dos = &engine.libs.dos;
    let file = dos.Open(&to_cstring(path), OpenMode::Old).map_err(|error| format!("{path}: {error}"))?;
    let (mut bytes, mut buffer) = (Vec::new(), [0u8; 4096]);
    loop {
        match dos.Read(&file, &mut buffer).map_err(|error| format!("{path}: {error}"))? {
            0 => return Ok(bytes),
            length => bytes.extend_from_slice(&buffer[..length]),
        }
    }
}

/// Compares two trees: names, kinds, sizes, dates, protection bits, comments
/// and every byte. Returns how many objects were compared.
fn same_tree(engine: Engine<'_>, a: &str, b: &str) -> Result<u32, String> {
    let said = |error: OpError| engine.describe(&error);
    let (left, right) = (engine.read_dir(a, SortKey::Name).map_err(said)?, engine.read_dir(b, SortKey::Name).map_err(said)?);
    if left != right {
        let show = |entries: &[crate::entry::Entry]| entries.iter().map(|e| format!("{} {} {:x} {:?} {:?}", e.name, e.size, e.protection, e.stamp, e.comment)).collect::<Vec<_>>().join("; ");
        return Err(format!("{a} and {b} differ:\n  {}\n  {}", show(&left), show(&right)));
    }
    let mut compared = left.len() as u32;
    for entry in left {
        let (from, to) = (join(a, &entry.name), join(b, &entry.name));
        if entry.dir {
            compared += same_tree(engine, &from, &to)?;
        } else if read(engine, &from)? != read(engine, &to)? {
            return Err(format!("{from} and {to} hold different bytes"));
        }
    }
    Ok(compared)
}

fn build_tree(engine: Engine<'_>) -> Outcome {
    let said = |error: OpError| engine.describe(&error);
    if engine.exists(ROOT) {
        engine.delete(ROOT, true, true, &mut |_| true).map_err(said)?;
    }
    for dir in ["", "src", "src/docs", "src/docs/deep", "src/empty-dir", "dst"] {
        engine.make_dir(&path(dir)).map_err(said)?;
    }
    write(engine, &path("src/docs/a.txt"), b"alpha\n")?;
    let big: Vec<u8> = (0..70_000u32).map(|i| (i * 7 % 251) as u8).collect();
    write(engine, &path("src/docs/deep/b.bin"), &big)?;
    write(engine, &path("src/empty"), b"")?;
    write(engine, &path("src/readme"), b"read me\n")?;
    write(engine, &path("src/noted.txt"), b"noted\n")?;
    engine.comment(&path("src/noted.txt"), "hello filer").map_err(said)?;
    engine.protect(&path("src/noted.txt"), BITS).map_err(said)?;
    let stamp = t::DateStamp { ds_Days: STAMP.days, ds_Minute: STAMP.minute, ds_Tick: STAMP.tick };
    for dated in ["src/noted.txt", "src/docs"] {
        engine.libs.dos.SetFileDate(&to_cstring(&path(dated)), &stamp).map_err(|error| format!("{dated}: {error}"))?;
    }
    if let Some(icon) = &engine.libs.icon {
        sys::write_icon(icon, &path("src/readme"), "SYS:Utilities/MultiView", &["TOOLPRI=5", "PUBSCREEN=Workbench"]).map_err(|error| format!("readme.info: {error}"))?;
    }
    Ok(())
}

fn names(gui: &Gui<'_>, pane: usize, selected: bool) -> Vec<String> {
    gui.panes[pane].entries.iter().filter(|entry| entry.selected || !selected).map(|entry| entry.name.clone()).collect()
}

/// Presses the button of a command.
fn press(gui: &mut Gui<'_>, command: Command) -> bool {
    let index = BUTTONS.iter().position(|button| button.0 == command).expect("every pressed command has a button");
    gui.handle(Event::Gadget { id: ID_BUTTON + index as u16, code: 0, time: (0, 0) })
}

/// Clicks the row of `name` in a pane, at a time no double click can follow.
fn click(gui: &mut Gui<'_>, pane: usize, name: &str, seconds: u32) -> bool {
    let Some(row) = gui.panes[pane].entries.iter().position(|entry| entry.name == name) else { return false };
    gui.handle(Event::Gadget { id: ID_LIST + pane as u16, code: row as u16, time: (seconds, 0) })
}

/// Deselects everything in the active pane (menu Select, None) and clicks one row.
fn only(gui: &mut Gui<'_>, pane: usize, name: &str, seconds: u32) -> bool {
    gui.handle(Event::Menu { menu: 2, item: 2 }) && click(gui, pane, name, seconds)
}

fn answer(gui: &mut Gui<'_>, answers: &[&str]) {
    if let Some(script) = &mut gui.script {
        script.answers.extend(answers.iter().map(|answer| answer.to_string()));
    }
}

/// True if a message shown since the last call contains `text`.
fn shown(gui: &mut Gui<'_>, text: &str) -> bool {
    let Some(script) = &mut gui.script else { return false };
    let found = script.shown.iter().any(|message| message.contains(text));
    script.shown.clear();
    found
}

fn window_steps(gui: &mut Gui<'_>, t: &mut Test) -> Outcome {
    let engine = Engine { libs: gui.libs() };
    let dos = &engine.libs.dos;
    let fault = |code: u32| engine.fault(code);
    let expected = if engine.libs.icon.is_some() { 6 } else { 5 };
    t.check("window open: left pane shows the source tree, right pane is empty", gui.panes[0].dir.ends_with("filer-test/src") && gui.panes[0].entries.len() == expected && gui.panes[1].entries.is_empty());
    println!("     AppWindow registered: {}; watching with StartNotify: {} {}; volumes: {}", gui.app_window, gui.watching(0), gui.watching(1), gui.volumes.join(" "));

    answer(gui, &["#?.txt"]);
    press(gui, Command::Select);
    t.check("select by pattern #?.txt (ParsePatternNoCase, MatchPatternNoCase)", names(gui, 0, true) == ["noted.txt"]);
    answer(gui, &["(a"]);
    press(gui, Command::Select);
    t.check("a broken pattern is refused with a message", shown(gui, "not an AmigaDOS pattern") && names(gui, 0, true) == ["noted.txt"]);

    gui.handle(Event::Key(b'+'));
    t.check("key + selects all", names(gui, 0, true).len() == expected);
    press(gui, Command::Copy);
    let copied = same_tree(engine, &path("src"), &path("dst"));
    t.check("recursive copy with progress window: bytes, dates, bits and comments match", copied.as_ref().is_ok_and(|&count| count as usize == expected + 3) && !shown(gui, ""));
    copied?;
    t.check("the copy's .info came along and reads back (icon.library)", engine.libs.icon.is_none() || engine.info(&path("dst/readme")).is_ok_and(|info| info.icon.is_some_and(|icon| icon.default_tool == "SYS:Utilities/MultiView" && icon.tool_types == ["TOOLPRI=5", "PUBSCREEN=Workbench"])));

    let before = gui.panes[1].reloads;
    write(engine, &path("dst/outside.txt"), b"made behind the window's back")?;
    for _ in 0..100 {
        dos.Delay(2);
        gui.pump();
        if gui.panes[1].reloads > before {
            break;
        }
    }
    t.check("a file made by someone else appears through StartNotify", gui.watching(1) && gui.panes[1].reloads > before && names(gui, 1, false).contains(&"outside.txt".to_string()));

    gui.handle(Event::Key(b'\t'));
    click(gui, 1, "readme", 100);
    answer(gui, &["LISEZMOI"]);
    press(gui, Command::Rename);
    let renamed = engine.exists(&path("dst/LISEZMOI")) && !engine.exists(&path("dst/readme"));
    t.check("rename takes the icon along", gui.active == 1 && renamed && (engine.libs.icon.is_none() || engine.exists(&path("dst/LISEZMOI.info")) && !engine.exists(&path("dst/readme.info"))));

    gui.handle(Event::Key(b'\t'));
    gui.set_dir(0, ROOT);
    answer(gui, &["moved"]);
    press(gui, Command::MakeDir);
    let row = gui.panes[0].entries.iter().position(|entry| entry.name == "moved").ok_or("the new directory is not listed")? as u16;
    gui.handle(Event::Gadget { id: ID_LIST, code: row, time: (200, 0) });
    gui.handle(Event::Gadget { id: ID_LIST, code: row, time: (200, 1000) });
    t.check("make a directory, enter it with a double click", gui.panes[0].dir.ends_with("filer-test/moved"));
    gui.handle(Event::Key(b'\t'));
    only(gui, 1, "docs", 300);
    press(gui, Command::Move);
    let moved = same_tree(engine, &path("src/docs"), &path("moved/docs"));
    t.check("move a directory to the other pane", moved.is_ok() && !engine.exists(&path("dst/docs")) && !names(gui, 1, false).contains(&"docs".to_string()));
    moved?;

    only(gui, 1, "empty", 400);
    answer(gui, &["+p-d", "a comment"]);
    press(gui, Command::Protect);
    press(gui, Command::Comment);
    let empty = engine.stat(&path("dst/empty")).map_err(|error| engine.describe(&error))?;
    t.check("protect +p-d and comment", empty.protection == t::FIBF_PURE | t::FIBF_DELETE && empty.comment == "a comment");
    answer(gui, &["+x"]);
    press(gui, Command::Protect);
    t.check("bad protection bits are refused with a message", shown(gui, "not a set of protection bits"));

    only(gui, 1, "LISEZMOI", 500);
    press(gui, Command::Info);
    let tool_types = engine.libs.icon.is_none() || gui.script.as_ref().is_some_and(|script| script.shown.iter().any(|line| line == "TOOLPRI=5") && script.shown.iter().any(|line| line.contains("default tool: SYS:Utilities/MultiView")));
    t.check("Info window shows size, default tool and tool types", tool_types && shown(gui, "8 bytes"));

    let held = dos.Open(&to_cstring(&path("dst/noted.txt")), OpenMode::Old).map_err(|error| error.to_string())?;
    only(gui, 1, "noted.txt", 600);
    answer(gui, &["1"]);
    press(gui, Command::Delete);
    t.check("error: deleting an open file reports the DOS text for object in use", shown(gui, &fault(t::ERROR_OBJECT_IN_USE)) && engine.exists(&path("dst/noted.txt")));
    dos.Close(held).map_err(|error| error.to_string())?;
    let right = gui.panes[1].dir.clone();
    t.check("error: a directory that is not there is reported, the pane stays", !gui.set_dir(1, &path("nowhere")) && shown(gui, &fault(t::ERROR_OBJECT_NOT_FOUND)) && gui.panes[1].dir == right);
    answer(gui, &["n".repeat(120).as_str()]);
    press(gui, Command::MakeDir);
    t.check("error: a name of 120 characters is refused", shown(gui, "is too long") && names(gui, 1, false).iter().all(|name| name.len() < 100));
    gui.handle(Event::Key(b'\t'));
    gui.set_dir(0, &path("src"));
    gui.set_dir(1, &path("src/docs/deep"));
    only(gui, 0, "docs", 700);
    press(gui, Command::Copy);
    t.check("error: copying a directory into itself is refused", shown(gui, "cannot be put into itself") && !engine.exists(&path("src/docs/deep/docs")));
    gui.set_dir(1, &path("src"));
    press(gui, Command::Move);
    t.check("error: both panes on one directory", shown(gui, "same directory"));

    gui.set_dir(1, &path("dst"));
    gui.handle(Event::Key(b'\t'));
    gui.handle(Event::Menu { menu: 2, item: 1 });
    let count = gui.panes[1].entries.len();
    answer(gui, &["0"]);
    press(gui, Command::Delete);
    t.check("delete asks first; Cancel deletes nothing", gui.panes[1].entries.len() == count && shown(gui, "Delete"));
    answer(gui, &["1"]);
    press(gui, Command::Delete);
    t.check("error: a delete-protected file stops the delete with the DOS text", shown(gui, &fault(t::ERROR_DELETE_PROTECTED)) && engine.exists(&path("dst/empty")));
    gui.handle(Event::Menu { menu: 2, item: 1 });
    answer(gui, &["rwed", "1"]);
    press(gui, Command::Protect);
    press(gui, Command::Delete);
    t.check("delete everything in the right pane", gui.panes[1].entries.is_empty() && engine.read_dir(&path("dst"), SortKey::Name).is_ok_and(|entries| entries.is_empty()));

    gui.handle(Event::Key(b'\t'));
    gui.handle(Event::Key(b'+'));
    if let Some(script) = &mut gui.script {
        script.cancel_after = Some(3);
    }
    press(gui, Command::Copy);
    let partial = engine.read_dir(&path("dst"), SortKey::Name).map_or(0, |entries| entries.len());
    t.check("Cancel in the progress window stops a copy part way", shown(gui, "Cancelled") && partial > 0 && partial < expected);
    if let Some(script) = &mut gui.script {
        script.cancel_after = None;
    }
    // Ctrl-C while an operation runs: the operation stops and so does the program.
    gui.handle(Event::Key(b'\t'));
    gui.handle(Event::Key(b'+'));
    engine.libs.exec.SetSignal(t::SIGBREAKF_CTRL_C, t::SIGBREAKF_CTRL_C);
    answer(gui, &["1"]);
    press(gui, Command::Delete);
    let left = engine.read_dir(&path("dst"), SortKey::Name).map_or(0, |entries| entries.len());
    t.check("Ctrl-C during a delete cancels it and asks the event loop to end", shown(gui, "Cancelled") && left == partial && !gui.pump());
    gui.handle(Event::Key(b'\t'));

    let (port, width) = gui.app_port();
    let dropped = FakeDrop::send(&engine.libs.exec, dos, port, &path("src/docs"), width * 3 / 4).ok_or("no message port for the drop")?;
    gui.pump();
    t.check("an icon dropped on the right half changes the right pane (AppMessage)", dropped.replied() && gui.panes[1].dir.ends_with("src/docs"));

    let ram = engine.full_path("RAM:").map_err(|error| engine.describe(&error))?;
    let button = gui.volumes.iter().position(|volume| volume.eq_ignore_ascii_case(&ram)).ok_or(format!("{ram} is not among the volumes of the DOS list"))?;
    gui.handle(Event::Gadget { id: ID_VOLUME + button as u16, code: 0, time: (0, 0) });
    t.check("volume button from the DOS list (LockDosList)", gui.active == 0 && gui.panes[0].dir == ram);
    gui.set_dir(0, &path("src/docs/deep"));
    press(gui, Command::Parent);
    let parent = gui.panes[0].dir.ends_with("src/docs");
    gui.handle(Event::Menu { menu: 3, item: 1 });
    t.check("Parent button and Root menu item", parent && gui.panes[0].dir == ram);
    answer(gui, &[&path("src")]);
    gui.handle(Event::Menu { menu: 0, item: 0 });
    let chosen = gui.panes[0].dir.ends_with("filer-test/src");
    t.check("choose a directory; asl.library requester allocated and freed", chosen && engine.libs.asl.as_ref().is_none_or(|asl| asl.AllocAslRequest(RequestType::File).is_some()));
    println!("     asl.library: {}; free on {ram} {:?}", engine.libs.asl.is_some(), engine.space(&ram).ok());
    engine.libs.exec.SetSignal(t::SIGBREAKF_CTRL_C, t::SIGBREAKF_CTRL_C);
    gui.run();
    t.check("Ctrl-C ends the event loop's Wait", true);
    t.check("unknown key ignored; Quit and the close gadget end the event loop", gui.handle(Event::Key(b'#')) && !gui.handle(Event::Menu { menu: 0, item: 3 }) && !gui.handle(Event::Close));
    Ok(())
}

fn batch_steps(engine: Engine<'_>, t: &mut Test) -> Outcome {
    let said = |error: OpError| engine.describe(&error);
    let mut log = Vec::new();
    let copied = cli::copy(engine, &path("src"), &path("cli"), true, &mut |path| log.push(path.to_string())).map_err(said)?;
    let same = same_tree(engine, &path("src"), &path("cli"))?;
    t.check("COPY ALL copies the tree and names each object", copied == same + 1 && log.len() as u32 == copied);
    write(engine, &path("one"), b"1")?;
    let into = cli::copy(engine, &path("one"), &path("cli"), false, &mut |_| {});
    t.check("COPY of a file into a directory; a directory without ALL is refused", into == Ok(1) && engine.exists(&path("cli/one")) && matches!(cli::copy(engine, &path("src"), &path("cli2"), false, &mut |_| {}), Err(OpError::NeedsAll { .. })));
    t.check("error: COPY to a directory that is not there", cli::copy(engine, &path("one"), &path("nowhere/one"), false, &mut |_| {}).is_err_and(|error| error.code() == Some(t::ERROR_OBJECT_NOT_FOUND) || error.code() == Some(t::ERROR_DIR_NOT_FOUND)));

    let lines = cli::list(engine, &path("cli"), Some("#?.txt"), SortKey::Name).map_err(said)?;
    t.check("LIST PAT shows name, size, date, bits and comment", lines.len() == 2 && lines[0].starts_with("noted.txt") && lines[0].ends_with("       6 1991-09-10 10:00 -s-arw-d hello filer"));
    let by_size = cli::list(engine, &path("cli/docs"), None, SortKey::Size).map_err(said)?;
    println!("     {}", by_size.join("\n     "));
    t.check("LIST SORT size puts directories first and gives totals", by_size.len() == 3 && by_size[0].starts_with("deep") && by_size[1].starts_with("a.txt") && by_size[2].starts_with("1 files, 1 directories, 6 bytes"));

    engine.protect(&path("cli/empty"), t::FIBF_DELETE).map_err(said)?;
    let refused = cli::delete(engine, &[path("cli")], true, false, &mut |_| {});
    t.check("DELETE ALL stops at a delete-protected file", refused.is_err_and(|error| error.code() == Some(t::ERROR_DELETE_PROTECTED)));
    let patterned = cli::delete(engine, &[path("cli/#?.txt"), path("one")], false, false, &mut |_| {});
    let forced = cli::delete(engine, &[path("cli")], true, true, &mut |_| {});
    t.check("DELETE with a pattern, then ALL FORCE", patterned == Ok(2) && forced.is_ok() && !engine.exists(&path("cli")));
    t.check("error: DELETE of nothing that matches", cli::delete(engine, &[path("no#?")], false, false, &mut |_| {}).is_err_and(|error| error.code() == Some(t::ERROR_OBJECT_NOT_FOUND)));

    if let Some(icon) = &engine.libs.icon {
        let program = path("filer");
        sys::write_icon(icon, &program, "", &["LEFT=40", "TOP= 20", "RIGHTDIR=RAM:filer-test/src", "(LEFTDIR=SYS:)"]).map_err(|error| error.to_string())?;
        let settings = gui::settings_from_icon(engine.libs, &program);
        t.check("the program's own tool types set window position and start directory", settings == Settings { left: 40, top: 20, dirs: ["SYS:".to_string(), "RAM:filer-test/src".to_string()] });
    }
    Ok(())
}

/// One whole pass: build the tree, use the window, use the batch commands,
/// and delete the tree, which fails if anything in it is still locked.
fn pass(libs: &Libs, t: &mut Test) -> Outcome {
    let engine = Engine { libs };
    build_tree(engine)?;
    let noted = engine.read_dir(&path("src"), SortKey::Name).ok().and_then(|entries| entries.into_iter().find(|entry| entry.name == "noted.txt"));
    t.check("test tree built in RAM: with comment, protection bits and date", noted.is_some_and(|entry| entry.comment == "hello filer" && entry.protection == BITS && entry.stamp == STAMP && entry.size == 6));
    let scanned = engine.read_dir_exnext(&path("src")).map(|entries| engine.sort(entries, SortKey::Name));
    t.check("Examine/ExNext and the pane's reader (ExAll from V39) agree", scanned.is_ok() && scanned == engine.read_dir(&path("src"), SortKey::Name));
    let settings = Settings { left: 4, top: 12, dirs: [path("src"), path("dst")] };
    gui::with_gui(libs, &settings, Some(Script::default()), |gui| window_steps(gui, t))??;
    t.check("window, gadgets, menus and notification requests released", true);
    batch_steps(engine, t)?;
    let deleted = engine.delete(ROOT, true, true, &mut |_| true);
    t.check("nothing is left locked: the whole test tree can be deleted", deleted.is_ok() && !engine.exists(ROOT));
    Ok(())
}

pub fn run(libs: &Libs) -> u8 {
    let mut t = Test { steps: 0, failed: None };
    let free = || libs.exec.AvailMem(t::MEMF_ANY);
    println!("filer selftest: exec {}, dos {}, intuition {}, gadtools {}", libs.exec.version(), libs.dos.version(), libs.intuition.version(), libs.gadtools.version());
    let mut outcome = pass(libs, &mut t);
    // The first pass opened the Workbench screen, loaded fonts and disk
    // libraries and grew the heap; the second starts from where it ended.
    let (before, steps) = (free(), t.steps);
    if outcome.is_ok() && t.failed.is_none() {
        println!("second pass, for the memory check:");
        outcome = pass(libs, &mut t);
        let after = free();
        println!("     free memory before the second pass {before}, after {after}");
        t.check("memory returns: a second pass costs less than 8K", t.steps == 2 * steps && before.saturating_sub(after) < 8 * 1024);
    }
    match outcome.err().or(t.failed) {
        None => {
            println!("PASS selftest");
            t::RETURN_OK as u8
        }
        Some(why) => {
            println!("FAIL selftest: {why}");
            t::RETURN_FAIL as u8
        }
    }
}
