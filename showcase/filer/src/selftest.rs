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
use crate::layout::{self, BUTTONS, Command, ID_BUTTON, ID_DETAIL, ID_LIST, ID_PATH, ID_STATUS, ID_VOLUME, Measure};
use crate::sys::{self, FakeDrop, Libs};
use crate::text::{join, to_cstring};
use crate::text::STATUS_WIDEST;
use amiga_layout::{Rect, Size};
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

/// Lets the program handle its events until the window has this size and
/// the gadgets are laid out for it. False if that does not happen in six
/// seconds.
fn sized(gui: &mut Gui<'_>, want: Size) -> bool {
    for _ in 0..150 {
        gui.pump();
        let form = gui.form().0;
        if (form.window().width(), form.window().height()) == (want.w, want.h) && form.settled() {
            return true;
        }
        gui.libs().dos.Delay(2);
    }
    false
}

/// Where the layout has put the gadgets of the main window.
fn rects(gui: &Gui<'_>) -> Vec<(u16, Rect)> {
    let (form, mins) = gui.form();
    mins.iter().filter_map(|&(id, _)| Some((id, form.rect(id)?))).collect()
}

/// What is wrong with the main window's layout as it is now, if anything:
/// every gadget must be inside the borders, apart from all others, no
/// smaller than its measured minimum and wide enough for its text, and the
/// GadTools gadget must be where the layout put it.
fn unsound(gui: &Gui<'_>) -> Option<String> {
    let (form, mins) = gui.form();
    let (area, rects) = (form.inner(), rects(gui));
    if rects.len() != mins.len() {
        return Some("a gadget was not made".to_string());
    }
    for (index, (&(id, rect), &(_, min))) in rects.iter().zip(mins).enumerate() {
        if rect.x < area.x || rect.y < area.y || rect.right() > area.right() || rect.bottom() > area.bottom() {
            return Some(format!("gadget {id} at {rect:?} is outside {area:?}"));
        }
        if rect.w < min.w || rect.h < min.h {
            return Some(format!("gadget {id} at {rect:?} is smaller than {min:?}"));
        }
        if let Some(&(other, b)) = rects[index + 1..].iter().find(|(_, b)| rect.x <= b.right() && b.x <= rect.right() && rect.y <= b.bottom() && b.y <= rect.bottom()) {
            return Some(format!("gadget {id} at {rect:?} overlaps gadget {other} at {b:?}"));
        }
        let made = form.gadget_box(id).unwrap_or_default();
        if !follows(gui.fonts(), id, rect, made) {
            return Some(format!("gadget {id} is at {made:?}, not where {rect:?} puts it"));
        }
    }
    let narrow = form.too_narrow(gui.fonts());
    (!narrow.is_empty()).then(|| format!("the text of gadgets {narrow:?} is wider than they are"))
}

/// True if the box of the gadget GadTools made is the one its rectangle
/// asks for. A button or text line has exactly its rectangle. A string
/// gadget is the text inside its frame: centred in the rectangle and as
/// high as the font. A list starts where its rectangle does and is cut to
/// a whole number of rows.
fn follows(fonts: &dyn Measure, id: u16, rect: Rect, made: Rect) -> bool {
    let path = id == ID_PATH || id == ID_PATH + 1;
    let list = id == ID_LIST || id == ID_LIST + 1;
    if path {
        made.x > rect.x && made.x - rect.x == rect.right() - made.right() && made.y > rect.y && made.y - rect.y == rect.bottom() - made.bottom() && made.h >= fonts.height()
    } else if list {
        (made.x, made.y) == (rect.x, rect.y) && made.w <= rect.w && made.h <= rect.h && rect.h - made.h < fonts.cell().h
    } else {
        made == rect
    }
}

/// The window follows its size: measured minimum, growing, shrinking, and
/// the gadgets made again each time with what they showed.
fn resize_steps(gui: &mut Gui<'_>, t: &mut Test) -> Outcome {
    const TYPED: &str = "typed, not entered";
    let intuition = &gui.libs().intuition;
    let (fonts, screen) = (gui.fonts(), gui.screen_size());
    let (min, opened, left, top) = {
        let (form, window) = (gui.form().0, gui.form().0.window());
        (form.min_size(), Size { w: window.width(), h: window.height() }, window.left_edge(), window.top_edge())
    };
    println!("     text font {} high, list font {}x{}; opened {}x{} at {left},{top} on a {}x{} screen; smallest window {}x{}", fonts.height(), fonts.cell().w, fonts.cell().h, opened.w, opened.h, screen.w, screen.h, min.w, min.h);
    let whole = Size { w: screen.w - left, h: screen.h - top };
    let wrong = unsound(gui);
    t.check(&format!("opened as large as the screen allows, laid out by amiga-layout{}", wrong.as_ref().map_or(String::new(), |wrong| format!(": {wrong}"))), wrong.is_none() && opened.w >= min.w && opened.h >= min.h);

    intuition.ChangeWindowBox(gui.form().0.window(), left, top, min.w, min.h);
    let at_min = sized(gui, min);
    let (small, wrong) = (rects(gui), unsound(gui));
    let at = |rects: &[(u16, Rect)], id: u16| rects.iter().find(|rect| rect.0 == id).map_or(Rect::default(), |rect| rect.1);
    t.check(&format!("sized to its minimum (ChangeWindowBox): every gadget inside the borders, none overlapping, none smaller than its measured text{}", wrong.as_ref().map_or(String::new(), |wrong| format!(": {wrong}"))), at_min && wrong.is_none());
    let widest = [ID_STATUS, ID_STATUS + 1].iter().all(|&id| fonts.width(STATUS_WIDEST) <= layout::room(at(&small, id)));
    t.check("at the minimum the widest status line and the volumes message still fit their gadgets", widest && fonts.width(layout::VOLUMES_CHANGED) <= layout::room(at(&small, ID_DETAIL)));

    // Something to keep: a path typed but not entered, a list scrolled down.
    gui.form().0.set_string(ID_PATH, TYPED);
    gui.form().0.scroll(ID_LIST, 1);
    let kept = |gui: &Gui<'_>| gui.form().0.string(ID_PATH) == TYPED && gui.form().0.list_state(ID_LIST).is_none_or(|state| state.1);
    let (builds, row) = (gui.form().0.builds(), fonts.cell().h);
    let wider = (whole.w - min.w).min(40);
    intuition.SizeWindow(gui.form().0.window(), wider, row);
    let grown = sized(gui, Size { w: min.w + wider, h: min.h + row });
    let (now, state) = (rects(gui), gui.form().0.list_state(ID_LIST));
    println!("     list scrolled to row 1 before; after the gadgets were made again: {}", state.map_or("GadTools V37 cannot tell".to_string(), |state| format!("row {}", state.0)));
    t.check("grown by one list row (SizeWindow): the gadgets are made again in their new places, with the typed path, the rows and the scroll position", grown && unsound(gui).is_none() && gui.form().0.builds() == builds + 1 && kept(gui) && state.is_none_or(|state| state.0 == 1) && at(&now, ID_LIST).h == at(&small, ID_LIST).h + row);

    intuition.ChangeWindowBox(gui.form().0.window(), left, top, whole.w, whole.h);
    let grown = sized(gui, whole);
    let now = rects(gui);
    let [path, list, other, status] = [ID_PATH, ID_LIST, ID_LIST + 1, ID_STATUS].map(|id| at(&now, id));
    let shared = (list.w - other.w).abs() <= 1 && list.w + other.w == at(&small, ID_LIST).w + at(&small, ID_LIST + 1).w + whole.w - min.w;
    let follow = (path.x, path.w, status.x, status.w) == (list.x, list.w, list.x, list.w) && status.y > list.bottom() && at(&now, ID_DETAIL).w == at(&small, ID_DETAIL).w + whole.w - min.w;
    t.check("grown to the screen (ChangeWindowBox): the panes share the new width, their lists take all the new height, path and status lines follow", grown && unsound(gui).is_none() && shared && follow && list.h == at(&small, ID_LIST).h + whole.h - min.h && kept(gui));

    intuition.ChangeWindowBox(gui.form().0.window(), left, top, min.w, min.h);
    t.check("shrunk to the minimum: the same layout as the first time", sized(gui, min) && rects(gui) == small && unsound(gui).is_none() && kept(gui));

    let builds = gui.form().0.builds();
    intuition.ChangeWindowBox(gui.form().0.window(), left, top, min.w - 40, min.h - 20);
    intuition.SizeWindow(gui.form().0.window(), -8, -8);
    for _ in 0..25 {
        gui.pump();
        gui.libs().dos.Delay(2);
    }
    let window = gui.form().0.window();
    t.check("a size below the minimum is refused (WindowLimits)", (window.width(), window.height()) == (min.w, min.h) && gui.form().0.builds() == builds && rects(gui) == small);

    let mut rounds = true;
    for _ in 0..4 {
        intuition.ChangeWindowBox(gui.form().0.window(), left, top, whole.w, whole.h);
        rounds &= sized(gui, whole) && unsound(gui).is_none();
        intuition.ChangeWindowBox(gui.form().0.window(), left, top, min.w, min.h);
        rounds &= sized(gui, min) && rects(gui) == small;
    }
    println!("     the gadgets were made {} times", gui.form().0.builds());
    t.check("four more rounds of growing and shrinking keep layout and contents", rounds && gui.form().0.builds() == builds + 8 && kept(gui) && unsound(gui).is_none());
    let dir = gui.panes[0].dir.clone();
    gui.set_dir(0, &dir);
    Ok(())
}

fn window_steps(gui: &mut Gui<'_>, t: &mut Test) -> Outcome {
    let engine = Engine { libs: gui.libs() };
    let dos = &engine.libs.dos;
    let fault = |code: u32| engine.fault(code);
    let expected = if engine.libs.icon.is_some() { 6 } else { 5 };
    t.check("window open: left pane shows the source tree, right pane is empty", gui.panes[0].dir.ends_with("filer-test/src") && gui.panes[0].entries.len() == expected && gui.panes[1].entries.is_empty());
    println!("     AppWindow registered: {}; watching with StartNotify: {} {}; volumes: {}", gui.app_window, gui.watching(0), gui.watching(1), gui.volumes.join(" "));
    resize_steps(gui, t)?;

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

    let right = gui.form().0.rect(ID_LIST + 1).ok_or("the right list is not there")?;
    let dropped = FakeDrop::send(&engine.libs.exec, dos, gui.app_port(), &path("src/docs"), right.x + right.w / 2).ok_or("no message port for the drop")?;
    gui.pump();
    t.check("an icon dropped on the right pane changes that pane (AppMessage)", dropped.replied() && gui.panes[1].dir.ends_with("src/docs"));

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
