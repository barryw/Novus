//! `filer --selftest`: builds a directory tree in `RAM:`, opens the real
//! window and drives the program through it without a user. Requesters are
//! answered from a script; clicks, keys and menu picks are the events the
//! window would deliver. One line per step, then `PASS selftest` or
//! `FAIL selftest: why`.

use crate::cli;
use crate::engine::{Engine, OpError};
use crate::entry::{SortKey, Stamp};
use crate::gt::Event;
use crate::gui::{self, Flow, Gui, Script, Settings, Stage};
use crate::layout::{self, BUTTONS, Command, ID_BUTTON, ID_DETAIL, ID_LIST, ID_PATH, ID_STATUS, ID_VOLUME, Measure};
use crate::sys::{self, FakeDrop, Libs};
use crate::text::{join, to_cstring};
use crate::text::STATUS_WIDEST;
use amiga_layout::{Rect, Size};
use amiga_sys::asl::RequestType;
use amiga_sys::dos::OpenMode;
use amiga_sys::intuition::{FULLMENUNUM, Window};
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
        sys::write_icon(icon, &path("src/readme"), Some("SYS:Utilities/MultiView"), &["TOOLPRI=5", "PUBSCREEN=Workbench"]).map_err(|error| format!("readme.info: {error}"))?;
        // The program's own icon, for "Save Settings" to write into.
        sys::write_icon(icon, &path("filer"), Some(""), &["DONOTWAIT", "LEFT=1"]).map_err(|error| format!("filer.info: {error}"))?;
    }
    Ok(())
}

const NOSUB: u16 = t::NOSUB as u16;
const ENABLED: u16 = t::ITEMENABLED as u16;
const CHECKED: u16 = t::CHECKED as u16;

/// Where the Style Guide menus have each command: menu and item, counted
/// as Intuition counts them, separator bars included.
const PLACES: [(Command, u16, u16); 20] = [
    (Command::About, 0, 0),
    (Command::Quit, 0, 2),
    (Command::Copy, 1, 0),
    (Command::Move, 1, 1),
    (Command::Rename, 1, 2),
    (Command::Delete, 1, 3),
    (Command::MakeDir, 1, 5),
    (Command::Protect, 1, 7),
    (Command::Comment, 1, 8),
    (Command::Info, 1, 9),
    (Command::All, 2, 0),
    (Command::Clear, 2, 1),
    (Command::Select, 2, 3),
    (Command::Parent, 3, 0),
    (Command::Root, 3, 1),
    (Command::Choose, 3, 2),
    (Command::OtherPane, 3, 4),
    (Command::Refresh, 3, 6),
    (Command::Icons, 4, 0),
    (Command::Save, 4, 2),
];
const BARS: [(u16, u16); 7] = [(0, 1), (1, 4), (1, 6), (2, 2), (3, 3), (3, 5), (4, 1)];
/// How many items, bars included, each menu has.
const ITEMS: [u16; 5] = [3, 10, 4, 7, 3];
/// The commands that need an entry to work on.
const FILE_COMMANDS: [Command; 7] = [Command::Copy, Command::Move, Command::Rename, Command::Delete, Command::Protect, Command::Comment, Command::Info];

/// The menu number of a command's item, as `IDCMP_MENUPICK` reports it.
fn number(command: Command) -> u16 {
    PLACES.iter().find(|place| place.0 == command).map_or(t::MENUNULL as u16, |place| FULLMENUNUM(place.1, place.2, NOSUB))
}

/// Picks a command's menu item: the event a real pick delivers.
fn pick(gui: &mut Gui<'_, '_, '_>, command: Command) -> bool {
    gui.handle(Event::Menu(number(command)))
}

/// True if a command's menu item is not ghosted: its real `ITEMENABLED` flag.
fn enabled(gui: &Gui<'_, '_, '_>, command: Command) -> bool {
    gui.flags(command).is_some_and(|flags| flags & ENABLED != 0)
}

/// What is wrong with the menus as they are now, if anything: the window
/// must have its strip, and every item and bar must be where the `NewMenu`
/// array puts it, found by its menu number with `ItemAddress`.
fn menus_unsound(gui: &Gui<'_, '_, '_>) -> Option<String> {
    let intuition = &gui.libs().intuition;
    let code = |menu: u16, item: u16| intuition.ItemAddress(gui.menus, FULLMENUNUM(menu, item, NOSUB)).map(|item| item.user_data());
    if let Some(place) = PLACES.iter().find(|place| code(place.1, place.2) != Some(place.0.code()) || gui.state.number(place.0) != Some(number(place.0))) {
        return Some(format!("{:?} is not item {} of menu {}", place.0, place.2, place.1));
    }
    if let Some(bar) = BARS.iter().find(|bar| code(bar.0, bar.1) != Some(0)) {
        return Some(format!("item {} of menu {} is not a bar", bar.1, bar.0));
    }
    if (0..5).any(|menu| code(menu, ITEMS[usize::from(menu)]).is_some()) || code(5, 0).is_some() {
        return Some("there are more items or menus than the array has".to_string());
    }
    // A window that has a strip takes no other.
    intuition.SetMenuStrip(gui.view.window(), gui.menus).is_some().then(|| "the window had no menu strip".to_string())
}

fn names(gui: &Gui<'_, '_, '_>, pane: usize, selected: bool) -> Vec<String> {
    gui.state.panes[pane].entries.iter().filter(|entry| entry.selected || !selected).map(|entry| entry.name.clone()).collect()
}

/// Presses the button of a command.
fn press(gui: &mut Gui<'_, '_, '_>, command: Command) -> bool {
    let index = BUTTONS.iter().position(|button| button.0 == command).expect("every pressed command has a button");
    gui.handle(Event::Gadget { id: ID_BUTTON + index as u16, code: 0, time: (0, 0) })
}

/// Clicks the row of `name` in a pane, at a time no double click can follow.
fn click(gui: &mut Gui<'_, '_, '_>, pane: usize, name: &str, seconds: u32) -> bool {
    let Some(row) = gui.state.panes[pane].entries.iter().position(|entry| entry.name == name) else { return false };
    gui.handle(Event::Gadget { id: ID_LIST + pane as u16, code: row as u16, time: (seconds, 0) })
}

/// Deselects everything in the active pane (menu Select, None) and clicks one row.
fn only(gui: &mut Gui<'_, '_, '_>, pane: usize, name: &str, seconds: u32) -> bool {
    pick(gui, Command::Clear) && click(gui, pane, name, seconds)
}

/// Types a directory into a pane's path field and enters it.
fn enter(gui: &mut Gui<'_, '_, '_>, pane: u16, dir: &str) -> bool {
    gui.view.set_string(ID_PATH + pane, dir);
    gui.handle(Event::Gadget { id: ID_PATH + pane, code: 0, time: (0, 0) })
}

fn answer(gui: &mut Gui<'_, '_, '_>, answers: &[&str]) {
    if let Some(script) = &mut gui.state.script {
        script.answers.extend(answers.iter().map(|answer| answer.to_string()));
    }
}

/// True if a message shown since the last call contains `text`.
fn shown(gui: &mut Gui<'_, '_, '_>, text: &str) -> bool {
    let Some(script) = &mut gui.state.script else { return false };
    let found = script.shown.iter().any(|message| message.contains(text));
    script.shown.clear();
    found
}

/// Where the layout has put the gadgets of the main window.
fn rects(gui: &Gui<'_, '_, '_>) -> Vec<(u16, Rect)> {
    let form = &gui.view;
    form.mins().iter().filter_map(|&(id, _)| Some((id, form.rect(id)?))).collect()
}

/// What is wrong with the main window's layout as it is now, if anything:
/// every gadget must be inside the borders, apart from all others, no
/// smaller than its measured minimum and wide enough for its text, and the
/// GadTools gadget must be where the layout put it.
fn unsound(gui: &Gui<'_, '_, '_>) -> Option<String> {
    let form = &gui.view;
    let (area, mins, rects) = (form.inner(), form.mins(), rects(gui));
    if rects.len() != mins.len() {
        return Some("a gadget was not made".to_string());
    }
    for (index, (&(id, rect), &(_, min))) in rects.iter().zip(&mins).enumerate() {
        if !area.contains(&rect) {
            return Some(format!("gadget {id} at {rect:?} is outside {area:?}"));
        }
        if rect.w < min.w || rect.h < min.h {
            return Some(format!("gadget {id} at {rect:?} is smaller than {min:?}"));
        }
        if let Some(&(other, b)) = rects[index + 1..].iter().find(|(_, b)| rect.intersects(b)) {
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
/// asks for. A button, text line or list has exactly its rectangle (the
/// layout grows a list by whole rows). A string gadget is the text inside
/// its frame: centred in the rectangle and as high as the font.
fn follows(fonts: &dyn Measure, id: u16, rect: Rect, made: Rect) -> bool {
    if id == ID_PATH || id == ID_PATH + 1 {
        made.x > rect.x && made.x - rect.x == rect.right() - made.right() && made.y > rect.y && made.y - rect.y == rect.bottom() - made.bottom() && made.h >= fonts.height()
    } else {
        made == rect
    }
}

/// What a look at the main window finds.
struct Seen {
    rects: Vec<(u16, Rect)>,
    size: Size,
    /// What is wrong with the layout or the menus, if anything.
    wrong: Option<String>,
    /// The typed path and the rows of the left list are still there.
    kept: bool,
    /// The first visible row of the left list, where GadTools can tell.
    top: Option<u16>,
    builds: u32,
    rebuilds: u32,
}

const TYPED: &str = "typed, not entered";

fn see(gui: &mut Gui<'_, '_, '_>) -> Seen {
    let window = gui.view.window();
    Seen {
        rects: rects(gui),
        size: Size { w: window.width(), h: window.height() },
        wrong: unsound(gui).or_else(|| menus_unsound(gui)),
        kept: gui.view.string(ID_PATH) == TYPED && gui.view.rows(ID_LIST) == gui.state.panes[0].entries.len(),
        top: gui.view.top(ID_LIST),
        builds: gui.view.builds(),
        rebuilds: gui.state.rebuilds,
    }
}

/// One session of the window: `change` it, let the program handle its
/// events until the window has the size `want` and the gadgets are laid out
/// for it, then look. Without `want` the events of half a second are
/// handled. Returns whether the size was reached (six seconds are allowed)
/// and what was seen.
fn after(stage: &mut Stage<'_>, change: impl FnOnce(&Window<'_>), want: Option<Size>, look: impl FnOnce(&mut Gui<'_, '_, '_>) -> Seen) -> Result<(bool, Seen), String> {
    let (mut change, mut look, mut tries) = (Some(change), Some(look), 0);
    let seen = stage.session(|gui| {
        if let Some(change) = change.take() {
            change(gui.view.window());
        }
        loop {
            gui.pump();
            // A new size: the session makes the gadgets again and comes back here.
            if let Some(turn) = gui.turn() {
                return turn;
            }
            let window = gui.view.window();
            let there = want.is_some_and(|want| (window.width(), window.height()) == (want.w, want.h) && gui.view.settled());
            tries += 1;
            if there || tries > if want.is_some() { 150 } else { 25 } {
                return Flow::Done(look.take().map(|look| (there, look(gui))));
            }
            gui.libs().dos.Delay(2);
        }
    })?;
    seen.ok_or_else(|| "the window was looked at twice".to_string())
}

/// The window follows its size: measured minimum, growing, shrinking, and
/// the gadgets made again each time with what they showed, under the same
/// menus.
fn resize_steps(stage: &mut Stage<'_>, t: &mut Test) -> Outcome {
    let said = |wrong: &Option<String>| wrong.as_ref().map_or(String::new(), |wrong| format!(": {wrong}"));
    let (libs, fonts, screen, min, left, top, opened) = stage.with(|gui| {
        let window = gui.view.window();
        (gui.libs(), gui.fonts(), gui.screen_size(), gui.view.min_size(), window.left_edge(), window.top_edge(), see(gui))
    })?;
    let intuition = &libs.intuition;
    println!("     text font {} high, list font {}x{}; opened {}x{} at {left},{top} on a {}x{} screen; smallest window {}x{}", fonts.height(), fonts.cell().w, fonts.cell().h, opened.size.w, opened.size.h, screen.w, screen.h, min.w, min.h);
    let whole = Size { w: screen.w - left, h: screen.h - top };
    t.check(&format!("opened as large as the screen allows, laid out by amiga-layout{}", said(&opened.wrong)), opened.wrong.is_none() && opened.size.w >= min.w && opened.size.h >= min.h);

    let at = |rects: &[(u16, Rect)], id: u16| rects.iter().find(|rect| rect.0 == id).map_or(Rect::default(), |rect| rect.1);
    let (at_min, small) = after(stage, |window| intuition.ChangeWindowBox(window, left, top, min.w, min.h), Some(min), |gui| {
        let seen = see(gui);
        // Something to keep: a path typed but not entered, a list scrolled down.
        gui.view.set_string(ID_PATH, TYPED);
        gui.view.scroll(ID_LIST, 1);
        seen
    })?;
    t.check(&format!("sized to its minimum (ChangeWindowBox): every gadget inside the borders, none overlapping, none smaller than its measured text{}", said(&small.wrong)), at_min && small.wrong.is_none());
    let widest = [ID_STATUS, ID_STATUS + 1].iter().all(|&id| fonts.width(STATUS_WIDEST) <= layout::room(at(&small.rects, id)));
    t.check("at the minimum the widest status line and the volumes message still fit their gadgets", widest && fonts.width(layout::VOLUMES_CHANGED) <= layout::room(at(&small.rects, ID_DETAIL)));

    let (row, wider) = (fonts.cell().h, (whole.w - min.w).min(40));
    let (grown, now) = after(stage, |window| intuition.SizeWindow(window, wider, row), Some(Size { w: min.w + wider, h: min.h + row }), see)?;
    println!("     list scrolled to row 1 before; after the gadgets were made again: {}", now.top.map_or("GadTools V37 cannot tell".to_string(), |top| format!("row {top}")));
    t.check(
        &format!("grown by one list row (SizeWindow): the gadgets are made again in their new places, with the typed path, the rows and the scroll position, and the menus are as before{}", said(&now.wrong)),
        grown && now.wrong.is_none() && now.rebuilds == small.rebuilds + 1 && now.kept && now.top.is_none_or(|top| top == 1) && at(&now.rects, ID_LIST).h == at(&small.rects, ID_LIST).h + row,
    );

    let (grown, now) = after(stage, |window| intuition.ChangeWindowBox(window, left, top, whole.w, whole.h), Some(whole), see)?;
    let [path, list, other, status] = [ID_PATH, ID_LIST, ID_LIST + 1, ID_STATUS].map(|id| at(&now.rects, id));
    let shared = (list.w - other.w).abs() <= 1 && list.w + other.w == at(&small.rects, ID_LIST).w + at(&small.rects, ID_LIST + 1).w + whole.w - min.w;
    let follow = (path.x, path.w, status.x, status.w) == (list.x, list.w, list.x, list.w) && status.y - list.bottom() == list.y - path.bottom() && at(&now.rects, ID_DETAIL).w == at(&small.rects, ID_DETAIL).w + whole.w - min.w;
    t.check("grown to the screen (ChangeWindowBox): the panes share the new width, their lists take the new height in whole rows, path and status lines follow", grown && now.wrong.is_none() && shared && follow && list.h == at(&small.rects, ID_LIST).h + (whole.h - min.h) / row * row && now.kept);

    let (shrunk, now) = after(stage, |window| intuition.ChangeWindowBox(window, left, top, min.w, min.h), Some(min), see)?;
    t.check("shrunk to the minimum: the same layout as the first time", shrunk && now.rects == small.rects && now.wrong.is_none() && now.kept);

    let below = |window: &Window<'_>| {
        intuition.ChangeWindowBox(window, left, top, min.w - 40, min.h - 20);
        intuition.SizeWindow(window, -8, -8);
    };
    let (_, refused) = after(stage, below, None, see)?;
    t.check("a size below the minimum is refused (WindowLimits)", refused.size == min && refused.rebuilds == now.rebuilds && refused.rects == small.rects);

    let (mut rounds, before, mut last) = (true, refused.rebuilds, refused);
    for _ in 0..4 {
        let (grown, now) = after(stage, |window| intuition.ChangeWindowBox(window, left, top, whole.w, whole.h), Some(whole), see)?;
        rounds &= grown && now.wrong.is_none();
        let (shrunk, now) = after(stage, |window| intuition.ChangeWindowBox(window, left, top, min.w, min.h), Some(min), see)?;
        rounds &= shrunk && now.rects == small.rects;
        last = now;
    }
    println!("     the gadgets were made {} times, {} of them when a size changed under them", last.builds, last.rebuilds);
    t.check(&format!("four more rounds of growing and shrinking keep layout, contents and menus{}", said(&last.wrong)), rounds && last.rebuilds == before + 8 && last.kept && last.wrong.is_none());

    // The program's own event loop: it waits, hands the new size to the
    // session, and is called again with the new gadgets.
    let (mut turns, mut handed) = (0, 0);
    let seen = stage.session(|gui| {
        turns += 1;
        if turns == 1 {
            intuition.SizeWindow(gui.view.window(), wider, row);
        } else {
            libs.exec.SetSignal(t::SIGBREAKF_CTRL_C, t::SIGBREAKF_CTRL_C);
        }
        match gui.run() {
            Flow::Done(()) => Flow::Done(see(gui)),
            Flow::Rebuild => {
                handed += 1;
                Flow::Rebuild
            }
            Flow::Remenu => Flow::Remenu,
        }
    })?;
    t.check("the event loop itself (Wait) leaves for a new size and comes back to the new gadgets", (turns, handed) == (2, 1) && seen.size == Size { w: min.w + wider, h: min.h + row } && seen.rebuilds == last.rebuilds + 1 && seen.wrong.is_none() && seen.kept);
    Ok(())
}

/// The menus: where the items are, what ghosts them, the checkmark, and a
/// pick of several items.
fn menu_steps(stage: &mut Stage<'_>, t: &mut Test, expected: usize) -> Outcome {
    let src = path("src");
    let said = stage.with(|gui| {
        let libs = gui.libs();
        let wrong = menus_unsound(gui);
        t.check(&format!("the window has its strip: 20 items and 7 bars in 5 menus, each found by its menu number (ItemAddress){}", wrong.as_ref().map_or(String::new(), |wrong| format!(": {wrong}"))), wrong.is_none());

        // A directory just entered has nothing chosen.
        let file = |gui: &Gui<'_, '_, '_>| FILE_COMMANDS.map(|command| enabled(gui, command));
        enter(gui, 0, &src);
        let (none, quiet) = (file(gui), !enabled(gui, Command::Clear) && enabled(gui, Command::MakeDir) && enabled(gui, Command::All) && enabled(gui, Command::Select));
        press(gui, Command::Delete);
        gui.handle(Event::Key(b'd'));
        let inert = !shown(gui, "");
        click(gui, 0, "readme", 50);
        let (one, marked) = (file(gui), enabled(gui, Command::Clear));
        pick(gui, Command::Clear);
        // Nothing is selected now, but the entry clicked last is still the one a command works on.
        let (last, unmarked) = (file(gui), !enabled(gui, Command::Clear));
        enter(gui, 0, &src);
        let again = file(gui);
        t.check("the file commands are ghosted with nothing chosen (ITEMENABLED read from the items), come back with a click, and are ghosted again in a new directory", none == [false; 7] && quiet && one == [true; 7] && marked && last == [true; 7] && unmarked && again == [false; 7]);
        t.check("a ghosted command's button and key do nothing either", inert);

        let below = enabled(gui, Command::Parent) && enabled(gui, Command::Root);
        pick(gui, Command::Root);
        let at_root = !enabled(gui, Command::Parent) && !enabled(gui, Command::Root) && !gui.state.panes[0].dir.contains('/');
        enter(gui, 0, &src);
        t.check("Parent and Root are ghosted at the root of a volume and come back below it", below && at_root && enabled(gui, Command::Parent) && enabled(gui, Command::Root));
        println!("     asl.library: {}; icon.library: {}", libs.asl.is_some(), libs.icon.is_some());
        t.check("Choose Directory... is ghosted without asl.library, Save Settings without icon.library", enabled(gui, Command::Choose) == libs.asl.is_some() && enabled(gui, Command::Save) == libs.icon.is_some());

        // A pick of two items in one go: the first names the second.
        let (first, second) = (number(Command::All), number(Command::OtherPane));
        let chained = libs.intuition.ItemAddress(gui.menus, first).map(|item| {
            sys::chain(&item, second);
            let went = gui.handle(Event::Menu(first));
            sys::chain(&item, t::MENUNULL as u16);
            went
        });
        t.check("a pick of two items (NextSelect) runs both, in order: Select All, then Other Pane", chained == Some(true) && names(gui, 0, true).len() == expected && gui.state.active == 1);
        let back = pick(gui, Command::OtherPane) && pick(gui, Command::Clear);
        t.check("one pick runs one: Other Pane, then Select None", back && gui.state.active == 0 && names(gui, 0, true).is_empty());

        pick(gui, Command::About);
        t.check("About... shows the program's name and version", shown(gui, concat!("Filer ", env!("CARGO_PKG_VERSION"))));
        let before = [gui.state.panes[0].reloads, gui.state.panes[1].reloads];
        pick(gui, Command::Refresh);
        t.check("Refresh reads both directories again", [gui.state.panes[0].reloads, gui.state.panes[1].reloads] == [before[0] + 1, before[1] + 1]);

        pick(gui, Command::Save);
        let window = gui.view.window();
        let wanted = Settings { left: window.left_edge(), top: window.top_edge(), dirs: [gui.state.panes[0].dir.clone(), gui.state.panes[1].dir.clone()], icons: true, icon: Some(path("filer")) };
        let saved = libs.icon.as_ref().is_none_or(|icon| gui::settings_from_icon(libs, &path("filer")) == wanted && sys::icon_info(icon, &path("filer")).is_some_and(|info| info.tool_types.iter().any(|entry| entry == "DONOTWAIT") && info.tool_types.len() == 6));
        t.check("Save Settings writes position, directories and ICONS into the icon's tool types and keeps the others", saved && !shown(gui, ""));
    });
    said?;

    // The checkmark of "Show Icons?" follows the program: changed by a key
    // and by a pick the strip is cleared, the item changed and the strip put
    // back, with the same gadgets in the window.
    let (mut turns, mut seen) = (0, Vec::new());
    stage.session(|gui| {
        let icons = names(gui, 0, false).iter().filter(|name| name.ends_with(".info")).count();
        seen.push((gui.flags(Command::Icons).is_some_and(|flags| flags & CHECKED != 0), gui.state.show_icons, icons, gui.view.builds(), menus_unsound(gui).is_none()));
        turns += 1;
        match turns {
            1 => drop(gui.handle(Event::Key(b'.'))),
            2 => drop(pick(gui, Command::Icons)),
            _ => return Flow::Done(()),
        }
        gui.turn().unwrap_or(Flow::Done(()))
    })?;
    let icons = usize::from(expected == 6);
    let builds = seen.first().map_or(0, |first| first.3);
    println!("     checkmark, state and .info files listed at each turn: {:?}", seen.iter().map(|turn| (turn.0, turn.1, turn.2)).collect::<Vec<_>>());
    t.check("the checkmark of Show Icons? follows the key `.` and back (CHECKED read from the item; ClearMenuStrip, set_flags, ResetMenuStrip), and the lists lose and regain the .info files", seen == [(true, true, icons, builds, true), (false, false, 0, builds, true), (true, true, icons, builds, true)]);
    Ok(())
}

fn window_steps(stage: &mut Stage<'_>, t: &mut Test) -> Outcome {
    let expected = stage.with(|gui| {
        let expected = if gui.libs().icon.is_some() { 6 } else { 5 };
        t.check("window open: left pane shows the source tree, right pane is empty", gui.state.panes[0].dir.ends_with("filer-test/src") && gui.state.panes[0].entries.len() == expected && gui.state.panes[1].entries.is_empty());
        println!("     AppWindow registered: {}; watching with StartNotify: {} {}; volumes: {}", gui.state.app_window, gui.watching(0), gui.watching(1), gui.state.volumes.join(" "));
        expected
    })?;
    resize_steps(stage, t)?;
    menu_steps(stage, t, expected)?;
    stage.with(|gui| file_steps(gui, t, expected))?
}

/// The file commands, by menu pick, button and key.
fn file_steps(gui: &mut Gui<'_, '_, '_>, t: &mut Test, expected: usize) -> Outcome {
    let engine = Engine { libs: gui.libs() };
    let dos = &engine.libs.dos;
    let fault = |code: u32| engine.fault(code);
    // The path typed during the size steps goes; the directory is shown again.
    enter(gui, 0, &path("src"));
    if let Some(script) = &mut gui.state.script {
        script.ghosted.clear();
    }

    answer(gui, &["#?.txt"]);
    pick(gui, Command::Select);
    t.check("select by pattern #?.txt (ParsePatternNoCase, MatchPatternNoCase)", names(gui, 0, true) == ["noted.txt"]);
    answer(gui, &["(a"]);
    press(gui, Command::Select);
    t.check("a broken pattern is refused with a message", shown(gui, "not an AmigaDOS pattern") && names(gui, 0, true) == ["noted.txt"]);

    gui.handle(Event::Key(b'+'));
    t.check("key + selects all", names(gui, 0, true).len() == expected);
    pick(gui, Command::Copy);
    let copied = same_tree(engine, &path("src"), &path("dst"));
    t.check("recursive copy with progress window: bytes, dates, bits and comments match", copied.as_ref().is_ok_and(|&count| count as usize == expected + 3) && !shown(gui, ""));
    copied?;
    let ghosted = gui.state.script.as_ref().map_or(Vec::new(), |script| script.ghosted.clone());
    t.check("while the requesters and the copy ran every menu item was ghosted, and afterwards the menus are back", ghosted.len() >= 4 && ghosted.iter().all(|&ghosted| ghosted) && enabled(gui, Command::MakeDir) && enabled(gui, Command::Copy));
    t.check("the copy's .info came along and reads back (icon.library)", engine.libs.icon.is_none() || engine.info(&path("dst/readme")).is_ok_and(|info| info.icon.is_some_and(|icon| icon.default_tool == "SYS:Utilities/MultiView" && icon.tool_types == ["TOOLPRI=5", "PUBSCREEN=Workbench"])));

    let before = gui.state.panes[1].reloads;
    write(engine, &path("dst/outside.txt"), b"made behind the window's back")?;
    for _ in 0..100 {
        dos.Delay(2);
        gui.pump();
        if gui.state.panes[1].reloads > before {
            break;
        }
    }
    t.check("a file made by someone else appears through StartNotify", gui.watching(1) && gui.state.panes[1].reloads > before && names(gui, 1, false).contains(&"outside.txt".to_string()));

    gui.handle(Event::Key(b'\t'));
    click(gui, 1, "readme", 100);
    answer(gui, &["LISEZMOI"]);
    pick(gui, Command::Rename);
    let renamed = engine.exists(&path("dst/LISEZMOI")) && !engine.exists(&path("dst/readme"));
    t.check("rename takes the icon along", gui.state.active == 1 && renamed && (engine.libs.icon.is_none() || engine.exists(&path("dst/LISEZMOI.info")) && !engine.exists(&path("dst/readme.info"))));

    gui.handle(Event::Key(b'\t'));
    gui.set_dir(0, ROOT);
    answer(gui, &["moved"]);
    pick(gui, Command::MakeDir);
    let row = gui.state.panes[0].entries.iter().position(|entry| entry.name == "moved").ok_or("the new directory is not listed")? as u16;
    gui.handle(Event::Gadget { id: ID_LIST, code: row, time: (200, 0) });
    gui.handle(Event::Gadget { id: ID_LIST, code: row, time: (200, 1000) });
    t.check("make a directory, enter it with a double click", gui.state.panes[0].dir.ends_with("filer-test/moved"));
    gui.handle(Event::Key(b'\t'));
    only(gui, 1, "docs", 300);
    pick(gui, Command::Move);
    let moved = same_tree(engine, &path("src/docs"), &path("moved/docs"));
    t.check("move a directory to the other pane", moved.is_ok() && !engine.exists(&path("dst/docs")) && !names(gui, 1, false).contains(&"docs".to_string()));
    moved?;

    only(gui, 1, "empty", 400);
    answer(gui, &["+p-d", "a comment"]);
    pick(gui, Command::Protect);
    pick(gui, Command::Comment);
    let empty = engine.stat(&path("dst/empty")).map_err(|error| engine.describe(&error))?;
    t.check("protect +p-d and comment", empty.protection == t::FIBF_PURE | t::FIBF_DELETE && empty.comment == "a comment");
    answer(gui, &["+x"]);
    press(gui, Command::Protect);
    t.check("bad protection bits are refused with a message", shown(gui, "not a set of protection bits"));

    only(gui, 1, "LISEZMOI", 500);
    pick(gui, Command::Info);
    let tool_types = engine.libs.icon.is_none() || gui.state.script.as_ref().is_some_and(|script| script.shown.iter().any(|line| line == "TOOLPRI=5") && script.shown.iter().any(|line| line.contains("default tool: SYS:Utilities/MultiView")));
    t.check("Info window shows size, default tool and tool types", tool_types && shown(gui, "8 bytes"));

    let held = dos.Open(&to_cstring(&path("dst/noted.txt")), OpenMode::Old).map_err(|error| error.to_string())?;
    only(gui, 1, "noted.txt", 600);
    answer(gui, &["1"]);
    press(gui, Command::Delete);
    t.check("error: deleting an open file reports the DOS text for object in use", shown(gui, &fault(t::ERROR_OBJECT_IN_USE)) && engine.exists(&path("dst/noted.txt")));
    dos.Close(held).map_err(|error| error.to_string())?;
    let right = gui.state.panes[1].dir.clone();
    t.check("error: a directory that is not there is reported, the pane stays", !gui.set_dir(1, &path("nowhere")) && shown(gui, &fault(t::ERROR_OBJECT_NOT_FOUND)) && gui.state.panes[1].dir == right);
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
    pick(gui, Command::All);
    let count = gui.state.panes[1].entries.len();
    answer(gui, &["0"]);
    pick(gui, Command::Delete);
    t.check("delete asks first; Cancel deletes nothing", gui.state.panes[1].entries.len() == count && shown(gui, "Delete"));
    answer(gui, &["1"]);
    press(gui, Command::Delete);
    t.check("error: a delete-protected file stops the delete with the DOS text", shown(gui, &fault(t::ERROR_DELETE_PROTECTED)) && engine.exists(&path("dst/empty")));
    pick(gui, Command::All);
    answer(gui, &["rwed", "1"]);
    press(gui, Command::Protect);
    press(gui, Command::Delete);
    t.check("delete everything in the right pane", gui.state.panes[1].entries.is_empty() && engine.read_dir(&path("dst"), SortKey::Name).is_ok_and(|entries| entries.is_empty()));

    gui.handle(Event::Key(b'\t'));
    gui.handle(Event::Key(b'+'));
    if let Some(script) = &mut gui.state.script {
        script.cancel_after = Some(3);
    }
    press(gui, Command::Copy);
    let partial = engine.read_dir(&path("dst"), SortKey::Name).map_or(0, |entries| entries.len());
    t.check("Cancel in the progress window stops a copy part way", shown(gui, "Cancelled") && partial > 0 && partial < expected);
    if let Some(script) = &mut gui.state.script {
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

    let right = gui.view.rect(ID_LIST + 1).ok_or("the right list is not there")?;
    let dropped = FakeDrop::send(&engine.libs.exec, dos, gui.app_port(), &path("src/docs"), right.x + right.w / 2).ok_or("no message port for the drop")?;
    gui.pump();
    t.check("an icon dropped on the right pane changes that pane (AppMessage)", dropped.replied() && gui.state.panes[1].dir.ends_with("src/docs"));

    let ram = engine.full_path("RAM:").map_err(|error| engine.describe(&error))?;
    let button = gui.state.volumes.iter().position(|volume| volume.eq_ignore_ascii_case(&ram)).ok_or(format!("{ram} is not among the volumes of the DOS list"))?;
    gui.handle(Event::Gadget { id: ID_VOLUME + button as u16, code: 0, time: (0, 0) });
    t.check("volume button from the DOS list (LockDosList)", gui.state.active == 0 && gui.state.panes[0].dir == ram);
    gui.set_dir(0, &path("src/docs/deep"));
    press(gui, Command::Parent);
    let parent = gui.state.panes[0].dir.ends_with("src/docs");
    pick(gui, Command::Root);
    t.check("Parent button and Root menu item", parent && gui.state.panes[0].dir == ram);
    // Without asl.library the item is ghosted and a pick of it does nothing.
    if enabled(gui, Command::Choose) {
        answer(gui, &[&path("src")]);
    }
    pick(gui, Command::Choose);
    let chosen = gui.state.panes[0].dir.ends_with("filer-test/src");
    t.check("choose a directory; asl.library requester allocated and freed", engine.libs.asl.as_ref().map_or(!chosen, |asl| chosen && asl.AllocAslRequest(RequestType::File).is_some()));
    println!("     free on {ram} {:?}", engine.space(&ram).ok());
    engine.libs.exec.SetSignal(t::SIGBREAKF_CTRL_C, t::SIGBREAKF_CTRL_C);
    t.check("Ctrl-C ends the event loop's Wait", matches!(gui.run(), Flow::Done(())));
    answer(gui, &["0"]);
    let stayed = pick(gui, Command::Quit) && shown(gui, "Quit Filer?");
    answer(gui, &["1"]);
    t.check("unknown key ignored; Quit Filer... asks and ends the event loop unless cancelled; the close gadget ends it", gui.handle(Event::Key(b'#')) && stayed && !pick(gui, Command::Quit) && !gui.handle(Event::Close));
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
        sys::write_icon(icon, &program, Some(""), &["LEFT=40", "TOP= 20", "RIGHTDIR=RAM:filer-test/src", "(LEFTDIR=SYS:)"]).map_err(|error| error.to_string())?;
        let settings = gui::settings_from_icon(engine.libs, &program);
        t.check("the program's own tool types set window position and start directory", settings == Settings { left: 40, top: 20, dirs: ["SYS:".to_string(), "RAM:filer-test/src".to_string()], icons: true, icon: Some(program) });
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
    let settings = Settings { left: 4, top: 12, dirs: [path("src"), path("dst")], icons: true, icon: Some(path("filer")) };
    gui::with_gui(libs, &settings, Some(Script::default()), |stage| window_steps(stage, t))??;
    t.check("window, gadgets, menus and notification requests released", true);
    batch_steps(engine, t)?;
    let deleted = engine.delete(ROOT, true, true, &mut |_| true);
    t.check("nothing is left locked: the whole test tree can be deleted", deleted.is_ok() && !engine.exists(ROOT));
    Ok(())
}

/// A window with its gadgets and menus, a checkmark changed and the strip
/// put back, and everything freed again.
fn rounds(libs: &Libs) -> Outcome {
    let settings = Settings { dirs: ["RAM:".to_string(), "RAM:".to_string()], ..Settings::default() };
    gui::with_gui(libs, &settings, Some(Script::default()), |stage| {
        let mut turns = 0;
        stage.session(|gui| {
            turns += 1;
            if turns > 2 {
                return Flow::Done(menus_unsound(gui));
            }
            pick(gui, Command::Icons);
            gui.turn().unwrap_or(Flow::Done(Some("the checkmark did not ask for a new strip".to_string())))
        })
    })??
    .map_or(Ok(()), Err)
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
        let passes = t.steps == 2 * steps;
        // Five more windows, each with menus made, attached, changed and freed.
        for _ in 0..5 {
            outcome = outcome.and_then(|()| rounds(libs));
        }
        let after = free();
        println!("     free memory before the second pass {before}, after it and five more windows with their menus {after}");
        t.check("memory returns: a second pass and five more windows with menus cost less than 8K", passes && before.saturating_sub(after) < 8 * 1024);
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
