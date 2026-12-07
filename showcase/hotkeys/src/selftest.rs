//! `--selftest`: drives the real program without a user. It creates the
//! broker, presses hotkeys through the input stream, talks to the ARexx
//! port from a second port, works the settings window's handlers, saves and
//! reloads, and checks that everything is gone afterwards.

use crate::app::{self, App, BROKER_NAME, Flow, Libs, PORT_NAME, Script, StartError, VERSION};
use crate::config::{self, Action, c_string, from_latin1};
use crate::gadgets::{self, Command as Menu, Control, MenuState, Panel, PanelEvent, Shell, menu_number};
use crate::keys::{self, Stroke};
use crate::layout::{self, CONTROLS, Slot};
use crate::options::Options;
use crate::os::{self, Broker, CxEvent, RexxClient, RexxOutcome};
use crate::strings::{Msg, Strings};
use amiga_sys::dos::Access;
use amiga_layout::{Rect, Size};
use amiga_sys::intuition::FULLMENUNUM;
use amiga_sys::icon::IconType;
use amiga_sys::types as t;
use amiga_sys::{Commodities, Rexxsyslib};
use std::process::ExitCode;

const CONFIG: &str = "RAM:hotkeys-selftest.cfg";
const OUTPUT: &str = "RAM:hotkeys-selftest.out";
const ICON: &std::ffi::CStr = c"RAM:hotkeys-selftest";
const OTHER_CONFIG: &str = "RAM:hotkeys-selftest-2.cfg";
const ENABLED: u16 = t::ITEMENABLED as u16;
const CHECKED: u16 = t::CHECKED as u16;
const TYPED: &str = "Hi, Amiga!\n";
const BINDINGS: &str = "# hotkeys selftest
\"ctrl alt t\" run Echo >RAM:hotkeys-selftest.out fired
\"ctrl alt i\" insert Hi, Amiga!\\n
\"ctrl alt w\" window Hotkeys
\"ctrl alt s\" screen Workbench
\"ctrl alt r\" rexx HOTKEYS VERSION
";

type Step = Result<String, String>;

#[derive(Default)]
struct Report {
    passed: usize,
    skipped: usize,
    failures: Vec<String>,
}

impl Report {
    fn step(&mut self, name: &str, result: Step) {
        match result {
            Ok(detail) => {
                println!("ok   {name}: {detail}");
                self.passed += 1;
            }
            Err(why) => {
                println!("FAIL {name}: {why}");
                self.failures.push(format!("{name}: {why}"));
            }
        }
    }

    fn skip(&mut self, name: &str, why: &str) {
        println!("skip {name}: {why}");
        self.skipped += 1;
    }
}

fn ensure(condition: bool, otherwise: impl FnOnce() -> String) -> Result<(), String> {
    if condition { Ok(()) } else { Err(otherwise()) }
}

/// Calls `done` every two ticks until it is true or `ticks` have passed.
fn wait_for(libs: &Libs, ticks: u32, mut done: impl FnMut() -> bool) -> bool {
    for _ in 0..ticks / 2 {
        if done() {
            return true;
        }
        libs.dos.Delay(2);
    }
    done()
}

/// The key press a hotkey description stands for.
fn stroke_for(cx: &Commodities, keys: &str) -> Result<Stroke, String> {
    let mut ix = os::blank_ix();
    cx.ParseIX(&c_string(keys), &mut ix).map_err(|code| format!("ParseIX \"{keys}\": {code}"))?;
    let stroke = Stroke::plain(ix.ix_Code, ix.ix_Qualifier);
    ensure(os::matches(cx, &ix, stroke), || format!("MatchIX does not match \"{keys}\" with its own key"))?;
    Ok(stroke)
}

pub fn run(libs: &Libs, strings: &Strings<'_>, options: &Options) -> ExitCode {
    let mut report = Report::default();
    println!("hotkeys selftest: priority {}, pop key \"{}\", popup {}", options.priority, options.popkey, options.popup);
    report.step("keymap", keymap(libs));
    report.step("config file", config_file());
    match &libs.icon {
        Some(_) => report.step("tool types", tool_types(libs)),
        None => report.skip("tool types", "icon.library is not there"),
    }
    report.step("strings", texts(libs, strings));
    report.step("window", bare_window(libs, strings));
    report.step("layout at the minimum", layout_minimum(libs, strings));
    report.step("resize", resizing(libs, strings));
    report.step("below the minimum", below_minimum(libs, strings));
    report.step("another font", another_font(libs, strings));
    report.step("resize memory", resize_memory(libs, strings));
    report.step("menus", menus(libs, strings));
    report.step("menus and a resize", menus_resized(libs, strings));
    report.step("menu memory", menu_memory(libs, strings));

    match (&libs.commodities, &libs.rexx) {
        (Some(cx), rexx) => {
            match rexx {
                Some(rexx) => commodity(libs, strings, options, cx, rexx, &mut report),
                None => report.skip("the commodity with ARexx", "rexxsyslib.library version 37 or later is not installed"),
            }
            report.step("without ARexx", without_arexx(libs, strings, options, cx));
            match rexx {
                Some(rexx) => report.step("memory", memory(libs, strings, options, cx, rexx)),
                None => report.skip("memory", "measured with the ARexx steps"),
            }
        }
        (None, _) => {
            report.skip("the commodity", "commodities.library is not installed: no broker, no hotkeys, no ARexx port");
            report.step("start without it", match App::start_with(libs, strings, options.clone(), None) {
                Err(error @ StartError::Missing(_)) => Ok(format!("refused: {error}")),
                Err(error) => Err(format!("refused for another reason: {error}")),
                Ok(_) => Err("started".into()),
            });
        }
    }
    for file in [CONFIG, OUTPUT, OTHER_CONFIG] {
        let _ = std::fs::remove_file(file);
    }
    match report.failures.first() {
        None if report.skipped == 0 => println!("PASS selftest: {} steps", report.passed),
        None => println!("PASS selftest: {} steps, {} skipped", report.passed, report.skipped),
        Some(first) => println!("FAIL selftest: {first}"),
    }
    if report.failures.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(10) }
}

// ------------------------------------------------- steps that need no broker

/// Text to key presses and back, through the current key map.
fn keymap(libs: &Libs) -> Step {
    let strokes = app::strokes(&libs.keymap, TYPED)?;
    ensure(strokes.len() == TYPED.len(), || format!("{} strokes for {} characters", strokes.len(), TYPED.len()))?;
    let mut back = Vec::new();
    for stroke in &strokes {
        back.extend(app::typed(&libs.keymap, stroke.code, stroke.qualifier).ok_or("MapRawKey failed")?);
    }
    ensure(back == b"Hi, Amiga!\r", || format!("the strokes type {:?}", from_latin1(&back)))?;
    let accent = match app::strokes(&libs.keymap, "\u{e9}") {
        Ok(strokes) if strokes[0].dead != [0; 4] => "e acute takes a dead key",
        Ok(_) => "e acute is one key",
        Err(_) => "e acute cannot be typed",
    };
    Ok(format!("MapANSI and MapRawKey agree on {} keys; {accent}", strokes.len()))
}

/// The test configuration, through a file in RAM:.
fn config_file() -> Step {
    let (bindings, errors) = config::parse(BINDINGS);
    ensure(bindings.len() == 5 && errors.is_empty(), || format!("{} bindings, errors {errors:?}", bindings.len()))?;
    std::fs::write(CONFIG, config::to_latin1(&config::format(&bindings, "selftest"))).map_err(|error| format!("write {CONFIG}: {error}"))?;
    let read = std::fs::read(CONFIG).map_err(|error| format!("read {CONFIG}: {error}"))?;
    ensure(config::parse(&from_latin1(&read)) == (bindings, Vec::new()), || "the file reads back differently".into())?;
    Ok(format!("5 bindings written to {CONFIG} and read back"))
}

/// The commodity settings, from the tool types of an icon made for the test.
fn tool_types(libs: &Libs) -> Step {
    let icon = libs.icon.as_ref().ok_or("no icon.library")?;
    let mut object = icon.GetDefDiskObject(IconType::Tool).ok_or("no default tool icon")?;
    let types = [c"CX_PRIORITY=7", c"CX_POPKEY=ctrl alt p", c"CX_POPUP=yes", c"DONOTWAIT", c"CONFIG=RAM:other.cfg"];
    os::with_tool_types(&mut object, &types, |object| icon.PutDiskObject(ICON, object)).map_err(|error| format!("PutDiskObject: {error}"))?;
    drop(object);
    let mut options = Options::default();
    {
        let object = icon.GetDiskObject(ICON).ok_or("the icon written cannot be read")?;
        options.apply_icon(icon, &object);
    }
    icon.DeleteDiskObject(ICON).map_err(|error| format!("DeleteDiskObject: {error}"))?;
    let wanted = Options { priority: 7, popkey: "ctrl alt p".into(), popup: true, config: "RAM:other.cfg".into() };
    ensure(options == wanted, || format!("read {options:?}"))?;
    Ok("CX_PRIORITY, CX_POPKEY, CX_POPUP and CONFIG read from an icon".into())
}

fn texts(libs: &Libs, strings: &Strings<'_>) -> Step {
    ensure(Msg::ALL.iter().all(|&msg| !strings.get(msg).is_empty()), || "an empty string".into())?;
    Ok(format!(
        "{} strings, {}",
        Msg::ALL.len(),
        match (&libs.locale, strings.translated()) {
            (None, _) => "built in: locale.library is not there",
            (Some(_), false) => "built in: no catalog for the user's language",
            (Some(_), true) => "from hotkeys.catalog",
        }
    ))
}

type View<'a, 'e, 'g, 'v> = &'a mut Panel<'e, 'g, 'v>;

/// Opens the settings window alone and runs `script` with it.
fn window<R>(libs: &Libs, strings: &Strings<'_>, face: Option<(&std::ffi::CStr, u16)>, items: &[String], script: impl FnOnce(&mut Shell<'_>) -> Result<R, String>) -> Result<R, String> {
    gadgets::with_shell(&libs.intuition, &libs.gadtools, &libs.graphics, &app::panel_text(strings), face, items, script).map_err(|error| format!("{error:?}"))?
}

/// Runs `script` once with the window's gadgets and menu strip attached.
fn once<R>(shell: &mut Shell<'_>, mut script: impl FnMut(View<'_, '_, '_, '_>) -> Result<R, String>) -> Result<R, String> {
    shell.drive(|panel| Some(script(panel))).map_err(|error| format!("{error:?}"))?
}

/// Runs `script` with the window's gadgets and menu strip attached, turn
/// after turn, counted from 1, until it says it is done. Between two turns
/// the window does what it put off: a checkmark changes, the gadgets are
/// made again.
fn turns(shell: &mut Shell<'_>, mut script: impl FnMut(usize, View<'_, '_, '_, '_>) -> Result<bool, String>) -> Result<(), String> {
    let mut turn = 0;
    shell
        .drive(|panel| {
            turn += 1;
            match script(turn, panel) {
                Ok(false) => None,
                Ok(true) => Some(Ok(())),
                Err(why) => Some(Err(why)),
            }
        })
        .map_err(|error| format!("{error:?}"))?
}

/// The settings window on its own: opens, fills, reads back, closes.
fn bare_window(libs: &Libs, strings: &Strings<'_>) -> Step {
    window(libs, strings, None, &["one".to_string()], |shell| {
        once(shell, |panel| {
            panel.set_rows(&["first".into(), "second".into(), "third".into()], Some(1));
            panel.set_text(Control::Hotkey, "ctrl alt x");
            panel.set_text(Control::Action, "insert Gr\u{fc}\u{df}e");
            panel.set_status("selftest");
            ensure(panel.text(Control::Hotkey) == "ctrl alt x" && panel.text(Control::Action) == "insert Gr\u{fc}\u{df}e", || "a string gadget does not hold what was put in it".into())?;
            let active = wait_for(libs, 50, || panel.frame().is_active());
            panel.set_rows(&[], None);
            ensure(panel.next_event().is_none(), || "an event nobody caused".into())?;
            Ok(format!("opened on the default public screen, {}, filled and closed", if active { "active" } else { "not active" }))
        })
    })
}

// ------------------------------------------------------- steps of the layout

/// The settings window alone, with three lines, a selected line, two
/// strings and a status line to keep.
fn bare<R>(libs: &Libs, strings: &Strings<'_>, face: Option<(&std::ffi::CStr, u16)>, script: impl FnOnce(&mut Shell<'_>) -> Result<R, String>) -> Result<R, String> {
    window(libs, strings, face, &[], |shell| {
        once(shell, |panel| {
            panel.set_rows(&["first".into(), "second".into(), "third".into()], Some(1));
            panel.set_text(Control::Hotkey, "ctrl alt x");
            panel.set_text(Control::Action, "insert Gr\u{fc}\u{df}e");
            panel.set_status("selftest");
            Ok(())
        })?;
        script(shell)
    })
}

/// What `bare` put in the gadgets is still there. From V39 the list gadget
/// itself is asked; before, only the panel's own record can be.
fn kept(panel: View<'_, '_, '_, '_>) -> Result<&'static str, String> {
    ensure(panel.text(Control::Hotkey) == "ctrl alt x" && panel.text(Control::Action) == "insert Gr\u{fc}\u{df}e", || format!("the strings are \"{}\" and \"{}\"", panel.text(Control::Hotkey), panel.text(Control::Action)))?;
    ensure(panel.status_shown() == "selftest", || format!("the status line shows \"{}\"", panel.status_shown()))?;
    ensure(panel.selected() == Some(1), || format!("line {:?} is selected", panel.selected()))?;
    match panel.list_state() {
        Some(line) => ensure(line == Some(1), || format!("the list gadget says line {line:?} is selected")).map(|()| "the list gadget, asked, has line 2 selected"),
        None => Ok("the list gadget cannot be asked before V39"),
    }
}

/// Serves the window for `ticks`, making its gadgets again whenever it has
/// another size, or until `done`. Nobody is at the mouse, so an event is a
/// failure.
fn serve(libs: &Libs, shell: &mut Shell<'_>, ticks: u32, mut done: impl FnMut(View<'_, '_, '_, '_>) -> bool) -> Result<bool, String> {
    let (mut turns, mut event) = (ticks / 2, None);
    let reached = shell
        .drive(|panel| {
            loop {
                event = event.or(panel.next_event());
                if panel.stopping() {
                    return None;
                }
                if done(panel) || turns == 0 {
                    return Some(done(panel));
                }
                turns -= 1;
                libs.dos.Delay(2);
            }
        })
        .map_err(|error| format!("{error:?}"))?;
    ensure(event.is_none(), || format!("an event nobody caused: {event:?}"))?;
    Ok(reached)
}

/// Asks for an inner size and serves the window until Intuition has made
/// it so and the gadgets are placed in it.
fn size_to(libs: &Libs, shell: &mut Shell<'_>, inner: Size) -> Result<(), String> {
    shell.resize(inner);
    let done = serve(libs, shell, 150, |panel| {
        let area = panel.frame().inner();
        (area.w, area.h) == (inner.w, inner.h) && panel.built() == area
    })?;
    ensure(done, || format!("asked for {}x{} inside; the window is {:?} inside and the gadgets are placed for {:?}", inner.w, inner.h, shell.inner(), shell.built()))
}

/// The layout in the window as it is now: every leaf inside the borders,
/// none overlapping, none below its measured size, and every gadget that
/// GadTools made inside its leaf.
fn follows(panel: View<'_, '_, '_, '_>) -> Result<Vec<(Slot, Rect)>, String> {
    let rects = panel.frame().placed()?;
    for control in CONTROLS {
        let leaf = layout::rect_of(&rects, Slot::Gadget(control)).ok_or("a leaf is missing")?;
        let actual = panel.gadget_box(control);
        // GadTools makes a list a whole number of lines high and puts a
        // string gadget inside the frame it draws; the other kinds are
        // their rectangle.
        let fits = match control {
            Control::List => leaf.contains(&actual) && (actual.x, actual.y, actual.w) == (leaf.x, leaf.y, leaf.w),
            Control::Hotkey | Control::Action => leaf.contains(&actual),
            _ => actual == leaf,
        };
        ensure(fits, || format!("the gadget of {control:?} is at {actual:?}, its leaf at {leaf:?}"))?;
    }
    Ok(rects)
}

fn list_of(rects: &[(Slot, Rect)]) -> Result<Rect, String> {
    layout::rect_of(rects, Slot::Gadget(Control::List)).ok_or_else(|| "no list".into())
}

fn layout_minimum(libs: &Libs, strings: &Strings<'_>) -> Step {
    bare(libs, strings, None, |shell| {
        let (least, opened) = (shell.min_size(), shell.inner());
        once(shell, |panel| follows(panel).map(drop))?;
        size_to(libs, shell, least)?;
        once(shell, |panel| {
            let rects = follows(panel)?;
            let (list, list_gadget) = (list_of(&rects)?, panel.gadget_box(Control::List));
            let (hotkey, action) = (layout::rect_of(&rects, Slot::Label(Control::Hotkey)).ok_or("no label")?, layout::rect_of(&rects, Slot::Label(Control::Action)).ok_or("no label")?);
            ensure((hotkey.x, hotkey.w) == (action.x, action.w), || format!("the labels are at {hotkey:?} and {action:?}"))?;
            // The status line shows each of its fixed messages whole, and of a
            // longer text what fits.
            for msg in [Msg::NoHelp, Msg::KeyHasNoName, Msg::PressKey] {
                panel.set_status(&strings.text(msg));
                ensure(panel.status_shown() == strings.text(msg), || format!("the status line shows \"{}\"", panel.status_shown()))?;
            }
            let long = "W".repeat(200);
            panel.set_status(&long);
            let cut = panel.status_shown().len();
            ensure(cut > 0 && cut < long.len() && long.starts_with(&panel.status_shown()), || format!("{cut} of 200 W shown"))?;
            Ok(format!(
                "font {} high; opened {}x{} inside, minimum {}x{}; at the minimum 12 leaves inside the borders, none overlapping, none below its measured size, 10 gadgets in their leaves, the list {} high in a leaf of {}, labels one column {} wide, the longest status message whole and {cut} of 200 W",
                panel.frame().font_height(), opened.w, opened.h, least.w, least.h, list_gadget.h, list.h, hotkey.w
            ))
        })
    })
}

/// The spare room the screen leaves the window beyond its minimum.
fn spare(shell: &Shell<'_>) -> Result<Size, String> {
    let (least, room) = (shell.min_size(), shell.room());
    let spare = Size { w: (room.w - least.w).min(120), h: (room.h - least.h).min(60) };
    ensure(spare.w >= 8 && spare.h >= 8, || format!("the screen leaves only {}x{} to resize in", spare.w, spare.h))?;
    Ok(spare)
}

fn resizing(libs: &Libs, strings: &Strings<'_>) -> Step {
    bare(libs, strings, None, |shell| {
        let (least, spare, line) = (shell.min_size(), spare(shell)?, shell.font_height());
        size_to(libs, shell, least)?;
        let (smallest, add) = once(shell, |panel| Ok((list_of(&follows(panel)?)?, (panel.gadget_box(Control::Add), panel.gadget_box(Control::Status)))))?;
        let mut asked = "";
        for (wider, taller) in [(spare.w, spare.h), (0, 0), (spare.w / 2, spare.h / 3), (spare.w / 4, spare.h), (3, 0)] {
            size_to(libs, shell, Size { w: least.w + wider, h: least.h + taller })?;
            asked = once(shell, |panel| {
                let list = list_of(&follows(panel)?)?;
                // The list grows by whole lines.
                let taller = taller - taller % line;
                ensure((list.w, list.h) == (smallest.w + wider, smallest.h + taller), || format!("{wider} wider and {taller} taller, the list went from {smallest:?} to {list:?}"))?;
                ensure((wider, taller) == (0, 0) || (panel.gadget_box(Control::Add), panel.gadget_box(Control::Status)) != add, || "the gadgets did not move".into())?;
                kept(panel)
            })?;
        }
        Ok(format!("5 sizes up to {}x{} more than the minimum: each time the gadgets were made again in the tree's rectangles, the list took all spare width and every whole line of spare height, and both strings, the status line and the selected line were kept; {asked}", spare.w, spare.h))
    })
}

fn below_minimum(libs: &Libs, strings: &Strings<'_>) -> Step {
    bare(libs, strings, None, |shell| {
        let (least, spare) = (shell.min_size(), spare(shell)?);
        let start = Size { w: least.w + spare.w / 2, h: least.h + spare.h / 2 };
        size_to(libs, shell, start)?;
        shell.resize(Size { w: least.w - 30, h: least.h - 20 });
        serve(libs, shell, 60, |_| false)?;
        let area = shell.inner();
        ensure(area.w >= least.w && area.h >= least.h, || format!("the window is {}x{} inside, below the minimum {}x{}", area.w, area.h, least.w, least.h))?;
        once(shell, |panel| {
            follows(panel)?;
            kept(panel)
        })?;
        let outcome = if (area.w, area.h) == (start.w, start.h) { "the window stayed as it was".to_string() } else { format!("the window went to {}x{}", area.w, area.h) };
        Ok(format!("asked for 30 by 20 less than the minimum {}x{}: {outcome}", least.w, least.h))
    })
}

/// The gadgets in a font that is not the screen's: nothing is laid out for
/// one size of font.
fn another_font(libs: &Libs, strings: &Strings<'_>) -> Step {
    let (usual, usual_least) = bare(libs, strings, None, |shell| Ok((shell.font_height(), shell.min_size())))?;
    // Both sizes of topaz are in the ROM; the one the screen does not use.
    let other = if usual == 9 { 8 } else { 9 };
    bare(libs, strings, Some((c"topaz.font", other as u16)), |shell| {
        let least = shell.min_size();
        ensure(shell.font_height() == other, || format!("topaz {other} is {} high", shell.font_height()))?;
        // Only the height follows the font's height: a proportional screen font may be taller and narrower.
        ensure((least.h > usual_least.h) == (other > usual) && least != usual_least, || format!("minimum {least:?} in topaz {other}, {usual_least:?} in the screen's font, {usual} high"))?;
        once(shell, |panel| follows(panel).map(drop))?;
        size_to(libs, shell, least)?;
        once(shell, |panel| {
            follows(panel)?;
            kept(panel)
        })?;
        Ok(format!("gadgets in topaz {other} on a screen whose font is {usual} high: minimum {}x{} against {}x{}, laid out and resized to it", least.w, least.h, usual_least.w, usual_least.h))
    })
}

/// Rounds of resizing, with the free memory compared.
fn resize_memory(libs: &Libs, strings: &Strings<'_>) -> Step {
    bare(libs, strings, None, |shell| {
        let (least, spare) = (shell.min_size(), spare(shell)?);
        let round = |shell: &mut Shell<'_>| -> Result<(), String> {
            for (wider, taller) in [(spare.w, spare.h), (0, 0), (spare.w / 2, spare.h / 2)] {
                size_to(libs, shell, Size { w: least.w + wider, h: least.h + taller })?;
            }
            Ok(())
        };
        // The first round settles what the system keeps for itself.
        round(shell)?;
        libs.dos.Delay(25);
        let (before, built) = (libs.exec.AvailMem(t::MEMF_ANY), shell.builds());
        for _ in 0..4 {
            round(shell)?;
        }
        libs.dos.Delay(25);
        let after = libs.exec.AvailMem(t::MEMF_ANY);
        let lost = i64::from(before) - i64::from(after);
        once(shell, kept)?;
        ensure(lost < 4096, || format!("{lost} bytes less free after 12 more resizes"))?;
        Ok(format!("4 rounds of 3 sizes, the gadgets made anew {} times: {lost} bytes less free ({after} free)", shell.builds() - built - 1))
    })
}

// -------------------------------------------------------- steps of the menus

/// The real `Flags` of every command's item: which are available, which checked.
fn flags_of(panel: View<'_, '_, '_, '_>) -> Result<MenuState, String> {
    let mut state = MenuState::default();
    for command in Menu::ALL {
        let flags = panel.item_flags(command).ok_or_else(|| format!("ItemAddress finds no item for {command:?}"))?;
        state = state.ghost(command, flags & ENABLED == 0).check(command, flags & CHECKED != 0);
    }
    Ok(state)
}

/// The items are what `state` says, by their real flags.
fn shows(panel: View<'_, '_, '_, '_>, state: MenuState, when: &str) -> Result<(), String> {
    let real = flags_of(panel)?;
    ensure(real == state, || format!("{when}: the items' flags say {real:?}, wanted {state:?}"))
}

/// Every command picked by its menu number arrives as that command.
fn picks_all(panel: View<'_, '_, '_, '_>, ghosted: u16) -> Result<(), String> {
    for command in Menu::ALL {
        panel.pick(menu_number(command));
        let (event, wanted) = (panel.next_event(), (ghosted & command.bit() == 0).then_some(PanelEvent::Menu(command)));
        ensure(event == wanted, || format!("picking {command:?} gave {event:?}"))?;
    }
    Ok(())
}

/// The menu strip on the real window: attached, every item where its menu
/// number says, picks decoded, ghosting and checkmarks following the state.
fn menus(libs: &Libs, strings: &Strings<'_>) -> Step {
    let nosub = t::NOSUB as u16;
    let ghosts = MenuState::default().ghost(Menu::Save, true).ghost(Menu::Remove, true).ghost(Menu::Test, true).ghost(Menu::Erase, true);
    let states = [ghosts.check(Menu::Enabled, true), ghosts.check(Menu::Popup, true), MenuState::default().check(Menu::Enabled, true).check(Menu::Popup, true), MenuState::default()];
    window(libs, strings, None, &[], |shell| {
        turns(shell, |turn, panel| {
            {
                {
                    if turn == 1 {
                        ensure(panel.strip_attached(), || "the window's MenuStrip is not the menus".into())?;
                        for command in Menu::ALL {
                            ensure(panel.command_at(menu_number(command)) == Some(command), || format!("ItemAddress: {command:?} is not at {:?}", command.place()))?;
                        }
                        // A bar is an item without a command; past the last item and menu there is nothing.
                        ensure(panel.command_at(FULLMENUNUM(0, 1, nosub)).is_none() && panel.command_at(FULLMENUNUM(0, 10, nosub)).is_none() && panel.command_at(FULLMENUNUM(4, 0, nosub)).is_none(), || "an item where there is none".into())?;
                        shows(panel, MenuState::default(), "as opened")?;
                        picks_all(panel, 0)?;
                        // Ghosting, there and back, with OffMenu and OnMenu.
                        panel.set_menu(ghosts);
                        shows(panel, ghosts, "ghosted")?;
                        ensure(!panel.stopping(), || "ghosting an item took the strip off".into())?;
                        picks_all(panel, ghosts.off)?;
                        panel.set_menu(MenuState::default());
                        shows(panel, MenuState::default(), "available again")?;
                        // Several items picked in one go.
                        panel.chain(Menu::Add, Some(Menu::Test));
                        panel.chain(Menu::Test, Some(Menu::Enabled));
                        panel.pick(menu_number(Menu::Add));
                        let chained = [panel.next_event(), panel.next_event(), panel.next_event(), panel.next_event()];
                        for command in [Menu::Add, Menu::Test, Menu::Enabled] {
                            panel.chain(command, None);
                        }
                        ensure(chained == [Some(PanelEvent::Menu(Menu::Add)), Some(PanelEvent::Menu(Menu::Test)), Some(PanelEvent::Menu(Menu::Enabled)), None], || format!("three items picked in one go gave {chained:?}"))?;
                    } else {
                        // The checkmarks asked for in the turn before are there.
                        ensure(panel.strip_attached(), || "the strip did not come back".into())?;
                        shows(panel, states[turn - 2], "after ResetMenuStrip")?;
                    }
                    let Some(&next) = states.get(turn - 1) else { return Ok(true) };
                    panel.set_menu(next);
                    ensure(panel.stopping(), || "a checkmark to change did not stop the panel".into())?;
                    // The ghosts change at once; the checkmarks only when the strip is off.
                    let now = flags_of(panel)?;
                    ensure(now.off == next.off && now.checked != next.checked, || format!("before the strip is reset the flags say {now:?}"))?;
                    Ok(false)
                }
            }
        })?;
        Ok("strip attached; 15 items found by menu number with ItemAddress, none where a bar or nothing is; every item picked by FULLMENUNUM arrives as its command; 4 items ghosted (ITEMENABLED off, picks ignored) and back; 3 items chained by NextSelect all arrive; 2 checkmarks set and cleared in 4 turns of ClearMenuStrip, set_flags, ResetMenuStrip".into())
    })
}

/// The menus stay what they were when the gadgets are made anew.
fn menus_resized(libs: &Libs, strings: &Strings<'_>) -> Step {
    let state = MenuState::default().ghost(Menu::Save, true).ghost(Menu::Undo, true).check(Menu::Popup, true);
    bare(libs, strings, None, |shell| {
        let (least, spare) = (shell.min_size(), spare(shell)?);
        shell.set_menu(state);
        let built = shell.builds();
        for (wider, taller) in [(spare.w, spare.h), (0, 0), (spare.w / 2, spare.h / 2)] {
            size_to(libs, shell, Size { w: least.w + wider, h: least.h + taller })?;
            once(shell, |panel| {
                ensure(panel.strip_attached(), || "no strip after the resize".into())?;
                shows(panel, state, "after a resize")?;
                picks_all(panel, state.off)?;
                kept(panel).map(drop)
            })?;
        }
        Ok(format!("3 sizes, the gadgets made anew {} times: each time the strip was attached again, Save and Undo still ghosted, Popup at Start? still checked, every other item picked", shell.builds() - built))
    })
}

/// Windows opened and closed with their menus made, changed and freed, with
/// the free memory compared.
fn menu_memory(libs: &Libs, strings: &Strings<'_>) -> Step {
    let round = || {
        bare(libs, strings, None, |shell| {
            let least = shell.min_size();
            for (turn, more) in [16, 0, 8].into_iter().enumerate() {
                // A checkmark and a ghost change, then the window's size.
                shell.set_menu(MenuState::default().ghost(Menu::Save, turn % 2 == 0).check(Menu::Enabled, turn % 2 == 1));
                size_to(libs, shell, Size { w: least.w + more, h: least.h + more / 2 })?;
                turns(shell, |turn, panel| {
                    panel.set_menu(MenuState::default().check(Menu::Popup, turn % 2 == 1));
                    Ok(turn == 4)
                })?;
            }
            Ok(())
        })
    };
    // The first rounds settle what the system keeps for itself.
    round()?;
    round()?;
    libs.dos.Delay(25);
    let before = libs.exec.AvailMem(t::MEMF_ANY);
    for _ in 0..4 {
        round()?;
    }
    libs.dos.Delay(25);
    let after = libs.exec.AvailMem(t::MEMF_ANY);
    let lost = i64::from(before) - i64::from(after);
    ensure(lost < 4096, || format!("{lost} bytes less free after 4 more windows"))?;
    Ok(format!("4 windows, each with menus made by CreateMenusA, laid out, attached, 3 resizes and 9 turns of ClearMenuStrip and ResetMenuStrip, then freed: {lost} bytes less free ({after} free)"))
}

// ---------------------------------------------------- steps of the commodity

fn commodity(libs: &Libs, strings: &Strings<'_>, options: &Options, cx: &Commodities, rexx: &Rexxsyslib, report: &mut Report) {
    if let Err(error) = std::fs::write(CONFIG, BINDINGS) {
        return report.step("start", Err(format!("write {CONFIG}: {error}")));
    }
    let options = Options { config: CONFIG.into(), popup: false, ..options.clone() };
    let mut app = match App::start(libs, strings, options.clone()) {
        Ok(app) => app,
        Err(error) => return report.step("start", Err(error.to_string())),
    };
    report.step("start", (|| {
        ensure(app.bindings.len() == 5, || format!("{} of 5 bindings loaded", app.bindings.len()))?;
        ensure(libs.exec.FindPort(PORT_NAME).is_some(), || "no public port HOTKEYS".into())?;
        Ok("broker created, 5 hotkeys parsed and attached, port HOTKEYS public".into())
    })());
    report.step("bad hotkeys", bad_hotkeys(&mut app));
    report.step("unique", unique(libs, strings, &options, &mut app));
    report.step("hotkey runs a command", hotkey_runs(libs, cx, &mut app));
    report.step("text is typed", text_is_typed(libs, &mut app));
    report.step("exchange commands", exchange(&mut app));
    report.step("settings window", settings(libs, strings, cx, &mut app));
    report.step("menu commands", menu_commands(libs, cx, &mut app));
    match RexxClient::new(rexx, &libs.exec) {
        Some(client) => {
            report.step("arexx commands", arexx(libs, &mut app, &client));
            report.step("arexx errors", arexx_errors(&mut app, &client));
            report.step("save and reload", reload(&mut app, &client));
            report.step("ctrl-c", {
                // The break signal, as Ctrl-C or the Break command raises it.
                libs.exec.SetSignal(t::SIGBREAKF_CTRL_C, t::SIGBREAKF_CTRL_C);
                app.run();
                Ok("the event loop ends on the break signal".into())
            });
            report.step("event loop", event_loop(cx, &mut app));
            report.step("arexx quit", (|| {
                let (outcome, flow) = ask(&mut app, &client, "QUIT")?;
                ensure(outcome.rc == 0 && flow == Some(Flow::Quit), || format!("rc {} and {flow:?}", outcome.rc))?;
                Ok("QUIT replied with rc 0 and ends the event loop".into())
            })());
        }
        None => report.step("arexx commands", Err("no second message port".into())),
    }
    if libs.guide.is_some() && libs.dos.Lock(c"PROGDIR:hotkeys.guide", Access::Read).is_ok() {
        report.step("help", help(libs, &mut app));
    } else {
        report.skip("help", "amigaguide.library or PROGDIR:hotkeys.guide is not there");
    }
    let pending = app.pending_replies();
    drop(app);
    report.step("shutdown", (|| {
        ensure(pending == 0, || format!("{pending} ARexx replies were still owed"))?;
        ensure(libs.exec.FindPort(PORT_NAME).is_none(), || "the port HOTKEYS is still public".into())?;
        // A unique broker of the same name can be made only if the old one is gone.
        Broker::new(cx, &libs.exec, BROKER_NAME, c"selftest", c"selftest", 0).map_err(|error| format!("the broker is still there: {error:?}"))?;
        Ok("the broker and the port HOTKEYS are gone".into())
    })());
}

fn bad_hotkeys(app: &mut App<'_>) -> Step {
    let bad = ["ctrl bogus", "f1 f2", "", "ctrl -", "rawkey 0x45"];
    for keys in bad {
        ensure(app.add_binding(keys, Action::Run("x".into())).is_err(), || format!("\"{keys}\" was accepted"))?;
    }
    ensure(app.bindings.len() == 5, || "a bad hotkey was kept".into())?;
    Ok(format!("{} bad descriptions refused", bad.len()))
}

/// A second start finds the first: it fails, and the first is told.
fn unique(libs: &Libs, strings: &Strings<'_>, options: &Options, app: &mut App<'_>) -> Step {
    match App::start(libs, strings, options.clone()) {
        Err(StartError::Running) => {}
        Err(error) => return Err(format!("the second start failed with: {error}")),
        Ok(_) => return Err("a second copy started".into()),
    }
    let mut flow = None;
    wait_for(libs, 100, || {
        flow = app.poll(None);
        flow.is_some()
    });
    ensure(flow == Some(Flow::Show), || format!("the first copy got {flow:?}"))?;
    Ok("a second start is refused and the first is asked to show its window".into())
}

/// Presses "ctrl alt t" in the input stream and waits for the file its
/// command writes.
fn hotkey_runs(libs: &Libs, cx: &Commodities, app: &mut App<'_>) -> Step {
    let _ = std::fs::remove_file(OUTPUT);
    app.broker.inject(&[stroke_for(cx, "ctrl alt t")?]);
    let mut content = Vec::new();
    let written = wait_for(libs, 500, || {
        app.poll(None);
        content = std::fs::read(OUTPUT).unwrap_or_default();
        !content.is_empty()
    });
    ensure(written, || format!("{OUTPUT} did not appear; status: {}", app.status))?;
    ensure(content == b"fired\n", || format!("{OUTPUT} holds {:?}", from_latin1(&content)))?;
    Ok(format!("AddIEvents, filter, sender, SystemTagList: {OUTPUT} holds \"fired\""))
}

/// Performs the insert binding with the tap on, and reads what arrives.
fn text_is_typed(libs: &Libs, app: &mut App<'_>) -> Step {
    app.broker.set_tap(true);
    let (reply, _) = app.execute("TRIGGER 2");
    let mut seen = Vec::new();
    wait_for(libs, 250, || {
        while let Some(event) = app.broker.next_event() {
            if let CxEvent::Tap { code, qualifier } = event {
                seen.extend(app::typed(&libs.keymap, code, qualifier).unwrap_or_default());
            }
        }
        seen.len() >= TYPED.len()
    });
    app.broker.set_tap(false);
    ensure(reply == Ok(None), || format!("TRIGGER 2: {reply:?}"))?;
    ensure(seen == b"Hi, Amiga!\r", || format!("{:?} arrived in the input stream", from_latin1(&seen)))?;
    Ok(format!("{:?} arrived in the input stream, key by key", TYPED))
}

/// The commands Exchange sends.
fn exchange(app: &mut App<'_>) -> Step {
    ensure(app.cx_event(CxEvent::Command(t::CXCMD_DISABLE), None).is_none() && !app.enabled, || "CXCMD_DISABLE".into())?;
    ensure(app.cx_event(CxEvent::Command(t::CXCMD_ENABLE), None).is_none() && app.enabled, || "CXCMD_ENABLE".into())?;
    ensure(app.cx_event(CxEvent::Command(t::CXCMD_APPEAR), None) == Some(Flow::Show), || "CXCMD_APPEAR".into())?;
    ensure(app.cx_event(CxEvent::Command(t::CXCMD_DISAPPEAR), None).is_none(), || "CXCMD_DISAPPEAR".into())?;
    ensure(app.cx_event(CxEvent::PopKey, None) == Some(Flow::Show), || "the pop key".into())?;
    ensure(app.cx_event(CxEvent::Command(t::CXCMD_KILL), None) == Some(Flow::Quit), || "CXCMD_KILL".into())?;
    Ok("disable, enable, appear, disappear, kill and the pop key".into())
}

/// The settings window with the commodity behind it: every gadget's
/// handler, the key capture, and the actions that need a window to find.
fn settings(libs: &Libs, strings: &Strings<'_>, cx: &Commodities, app: &mut App<'_>) -> Step {
    let typing = app.with_shell(|app, shell| once(shell, |panel| settings_script(libs, strings, cx, app, panel))).map_err(|error| format!("{error:?}"))??;
    app.stop_capture();
    Ok(format!("add, remove, select, test, capture (3 keys named by keymap and commodities), {typing}, window and screen actions, save, close"))
}

fn settings_script(libs: &Libs, strings: &Strings<'_>, cx: &Commodities, app: &mut App<'_>, panel: View<'_, '_, '_, '_>) -> Result<&'static str, String> {
    let used = |app: &mut App<'_>, panel: View<'_, '_, '_, '_>, control| app.panel_event(panel, PanelEvent::Used(control, 0));

    panel.set_text(Control::Hotkey, "ctrl alt x");
    panel.set_text(Control::Action, "insert x");
    used(app, panel, Control::Add);
    ensure(app.bindings.len() == 6, || format!("Add: {}", app.status))?;
    panel.set_text(Control::Action, "fly away");
    used(app, panel, Control::Add);
    ensure(app.bindings.len() == 6, || "Add took a bad action".into())?;
    ensure(app.poll(Some(panel)).is_none(), || "an event nobody caused".into())?;

    app.panel_event(panel, PanelEvent::Used(Control::List, 0));
    ensure(panel.text(Control::Hotkey) == "ctrl alt t" && panel.text(Control::Action).starts_with("run Echo"), || "choosing a line does not fill the gadgets".into())?;
    app.panel_event(panel, PanelEvent::Used(Control::List, 5));
    used(app, panel, Control::Remove);
    ensure(app.bindings.len() == 5, || format!("Remove: {}", app.status))?;
    used(app, panel, Control::Remove);
    ensure(app.bindings.len() == 5, || "Remove without a choice removed something".into())?;

    // Test sends an ARexx command to this program's own port and gets the reply.
    panel.set_text(Control::Action, "rexx HOTKEYS VERSION");
    used(app, panel, Control::Test);
    ensure(wait_for(libs, 100, || app.poll(Some(panel)).is_some() || app.last_reply.is_some()), || format!("Test: no ARexx reply; status: {}", app.status))?;
    let reply = app.last_reply.take();
    ensure(reply.as_ref().is_some_and(|reply| reply.rc == 0 && reply.result.as_deref() == Some(VERSION.as_bytes())), || format!("Test: reply {reply:?}"))?;
    ensure(app.perform(&Action::Rexx { port: "NO.SUCH.PORT".into(), command: "x".into() }).is_err(), || "a command went to a port that is not there".into())?;

    // Capture: the next key press, wherever it goes, names the hotkey.
    for (stroke, name) in [(stroke_for(cx, "ctrl alt k")?, "ctrl alt k"), (Stroke::plain(0x50, keys::LCOMMAND), "lcommand f1"), (Stroke::plain(0x45, 1), "shift esc")] {
        panel.set_text(Control::Hotkey, "");
        used(app, panel, Control::Capture);
        app.broker.inject(&[stroke]);
        let captured = wait_for(libs, 100, || {
            app.poll(Some(panel));
            !panel.text(Control::Hotkey).is_empty()
        });
        ensure(captured && panel.text(Control::Hotkey) == name, || format!("Capture of {name}: \"{}\"; status: {}", panel.text(Control::Hotkey), app.status))?;
    }

    // Typed text ends up where typing goes: in the active string gadget.
    panel.set_text(Control::Action, "");
    let typing = if wait_for(libs, 100, || panel.frame().is_active()) && panel.activate(Control::Action) {
        app.perform(&Action::Insert("Typed by hotkeys".into()))?;
        ensure(wait_for(libs, 150, || panel.text(Control::Action) == "Typed by hotkeys"), || format!("the active string gadget holds \"{}\"", panel.text(Control::Action)))?;
        "text typed into the active string gadget"
    } else {
        "the window is not active, so typing into it was not tried"
    };

    // The window and screen actions, with a window to find.
    let own = strings.text(Msg::WindowTitle).to_ascii_uppercase();
    ensure(app.perform(&Action::Window(own)).is_ok(), || "the settings window was not found by its title".into())?;
    ensure(app.perform(&Action::Window("No such window anywhere".into())).is_err(), || "a window that is not there was found".into())?;
    ensure(app.perform(&Action::Screen("Workbench".into())).is_ok(), || "the Workbench screen was not found".into())?;
    ensure(app.perform(&Action::Screen("No.Such.Screen".into())).is_err(), || "a screen that is not there was found".into())?;

    used(app, panel, Control::Save);
    ensure(app.status.starts_with("Saved") || app.status.contains(CONFIG), || format!("Save: {}", app.status))?;
    ensure(app.panel_event(panel, PanelEvent::Close) == Some(Flow::Hide), || "the close gadget".into())?;
    Ok(typing)
}

/// Picks menu items by their menu numbers, as a MENUPICK message does, and
/// lets the program deal with them.
fn pick(app: &mut App<'_>, panel: View<'_, '_, '_, '_>, items: &[Menu]) -> Option<Flow> {
    for &item in items {
        panel.pick(menu_number(item));
    }
    app.poll(Some(panel))
}

/// The items of `items` are all ghosted, or all available, by their real flags.
fn ghosted(panel: View<'_, '_, '_, '_>, items: &[Menu], wanted: bool, when: &str) -> Result<(), String> {
    let state = flags_of(panel)?;
    match items.iter().find(|item| (state.off & item.bit() != 0) != wanted) {
        Some(item) => Err(format!("{when}: {item:?} is {}", if wanted { "available" } else { "ghosted" })),
        None => Ok(()),
    }
}

fn script<'a>(app: &'a mut App<'_>) -> &'a mut Script {
    app.script.get_or_insert_with(Script::default)
}

/// Every menu command, through the handler a MENUPICK goes to, with the
/// commodity behind it. Where the user would be asked, the answer is given.
fn menu_commands(libs: &Libs, cx: &Commodities, app: &mut App<'_>) -> Step {
    let icon = std::mem::replace(&mut app.icon, ICON.to_string_lossy().into_owned());
    app.script = Some(Script::default());
    let result = app.with_shell(|app, shell| menu_script(libs, cx, app, shell)).map_err(|error| format!("{error:?}")).and_then(|result| result);
    app.stop_capture();
    (app.script, app.icon) = (None, icon);
    let _ = std::fs::remove_file(OTHER_CONFIG);
    result
}

fn menu_script(libs: &Libs, cx: &Commodities, app: &mut App<'_>, shell: &mut Shell<'_>) -> Step {
    let before = app.bindings.clone();
    let saved = |path: &str| std::fs::read(path).map(|bytes| config::parse(&from_latin1(&bytes)).0).map_err(|error| format!("read {path}: {error}"));
    let selection = [Menu::Remove, Menu::Test, Menu::Erase];
    let (settings, shortcut) = once(shell, |panel| {
        app.poll(Some(panel));
        ghosted(panel, &selection, true, "nothing selected")?;
        ghosted(panel, &[Menu::Save], true, "nothing to save")?;
        ghosted(panel, &[Menu::Open, Menu::SaveAs, Menu::Hide, Menu::About, Menu::Quit, Menu::Add, Menu::Capture, Menu::Enabled, Menu::Popup], false, "at the start")?;
        ensure(pick(app, panel, &[Menu::Remove, Menu::Erase, Menu::Test, Menu::Save]).is_none() && app.bindings == before && app.last_reply.is_none(), || "a ghosted item did something".into())?;

        // A selected binding, then Add, Undo twice, Erase.
        app.panel_event(panel, PanelEvent::Used(Control::List, 0));
        app.poll(Some(panel));
        ghosted(panel, &selection, false, "a binding selected")?;
        panel.set_text(Control::Hotkey, "ctrl alt x");
        panel.set_text(Control::Action, "insert x");
        pick(app, panel, &[Menu::Add]);
        ensure(app.bindings.len() == 6 && app.dirty, || format!("Add: {}", app.status))?;
        ghosted(panel, &[Menu::Save, Menu::Undo], false, "after Add")?;
        // A real key press: Right-Amiga S goes through Intuition's menus.
        // No string gadget is active yet; one that is takes the key.
        let shortcut = if wait_for(libs, 100, || panel.frame().is_active()) {
            app.broker.inject(&[stroke_for(cx, "rcommand s")?]);
            ensure(wait_for(libs, 150, || app.poll(Some(panel)).is_some() || !app.dirty), || format!("Right-Amiga S saved nothing; status: {}", app.status))?;
            ensure(saved(CONFIG)?.len() == 6, || "Right-Amiga S did not write the file".into())?;
            "Right-Amiga S pressed in the input stream came back as a MENUPICK and saved"
        } else {
            "the window is not active, so no real shortcut was pressed"
        };
        pick(app, panel, &[Menu::Undo]);
        ensure(app.bindings == before, || format!("Undo left {} bindings", app.bindings.len()))?;
        ghosted(panel, &selection, true, "after Undo")?;
        pick(app, panel, &[Menu::Undo]);
        ensure(app.bindings.len() == 6, || "Undo did not bring the binding back".into())?;
        app.panel_event(panel, PanelEvent::Used(Control::List, 5));
        app.poll(Some(panel));
        ghosted(panel, &selection, false, "the new binding selected")?;
        pick(app, panel, &[Menu::Erase]);
        ensure(app.bindings == before, || format!("Erase: {}", app.status))?;
        ghosted(panel, &selection, true, "after Erase")?;

        // Save, Save As, Open.
        ghosted(panel, &[Menu::Save], false, "bindings changed")?;
        pick(app, panel, &[Menu::Save]);
        ensure(!app.dirty && saved(CONFIG)? == before, || format!("Save: {}", app.status))?;
        ghosted(panel, &[Menu::Save], true, "after Save")?;
        script(app).file = Some(OTHER_CONFIG.into());
        pick(app, panel, &[Menu::SaveAs]);
        ensure(app.options.config == OTHER_CONFIG && saved(OTHER_CONFIG)? == before, || format!("Save As: {}", app.status))?;
        std::fs::write(CONFIG, "\"ctrl alt t\" run Echo one\n\"ctrl alt i\" insert two\n").map_err(|error| format!("write {CONFIG}: {error}"))?;
        script(app).file = None;
        pick(app, panel, &[Menu::Open]);
        ensure(app.options.config == OTHER_CONFIG && app.bindings == before, || "a cancelled Open did something".into())?;
        script(app).file = Some(CONFIG.into());
        pick(app, panel, &[Menu::Open]);
        ensure(app.options.config == CONFIG && app.bindings.len() == 2 && !app.dirty, || format!("Open: {}", app.status))?;
        ghosted(panel, &[Menu::Save], true, "after Open")?;
        pick(app, panel, &[Menu::Undo]);
        ensure(app.bindings == before && app.dirty, || "Undo did not bring back the bindings from before Open".into())?;
        pick(app, panel, &[Menu::Save]);
        ensure(!app.dirty && saved(CONFIG)? == before, || format!("Save: {}", app.status))?;

        // Test sends the selected binding's ARexx command; Capture is an
        // operation in progress until a key arrives.
        app.panel_event(panel, PanelEvent::Used(Control::List, 4));
        app.poll(Some(panel));
        pick(app, panel, &[Menu::Test]);
        ensure(wait_for(libs, 100, || app.poll(Some(panel)).is_some() || app.last_reply.is_some()), || format!("Test: no ARexx reply; status: {}", app.status))?;
        let reply = app.last_reply.take();
        ensure(reply.as_ref().is_some_and(|reply| reply.result.as_deref() == Some(VERSION.as_bytes())), || format!("Test: reply {reply:?}"))?;
        panel.set_text(Control::Hotkey, "");
        pick(app, panel, &[Menu::Capture]);
        ghosted(panel, &[Menu::Capture], true, "capturing")?;
        app.broker.inject(&[stroke_for(cx, "ctrl alt k")?]);
        ensure(wait_for(libs, 100, || app.poll(Some(panel)).is_some() || panel.text(Control::Hotkey) == "ctrl alt k"), || format!("Capture: \"{}\"", panel.text(Control::Hotkey)))?;
        ghosted(panel, &[Menu::Capture], false, "captured")?;

        pick(app, panel, &[Menu::About]);
        ensure(script(app).asked.last().is_some_and(|text| text.starts_with(VERSION)), || "About does not show the version".into())?;

        // Save Settings: the icon's own tool types stay, the settings are replaced.
        let settings = match &libs.icon {
            Some(icon) => {
                let mut object = icon.GetDefDiskObject(IconType::Tool).ok_or("no default tool icon")?;
                os::with_tool_types(&mut object, &[c"DONOTWAIT", c"cx_priority=99", c"CX_POPUP=YES"], |object| icon.PutDiskObject(ICON, object)).map_err(|error| format!("PutDiskObject: {error}"))?;
                drop(object);
                ghosted(panel, &[Menu::SaveSettings], false, "icon.library is there")?;
                pick(app, panel, &[Menu::SaveSettings]);
                let mut read = Options { popup: true, ..Options::default() };
                let kept = {
                    let object = icon.GetDiskObject(ICON).ok_or_else(|| format!("no icon was written: {}", app.status))?;
                    read.apply_icon(icon, &object);
                    icon.FindToolType(&object, c"DONOTWAIT").is_some()
                };
                icon.DeleteDiskObject(ICON).map_err(|error| format!("DeleteDiskObject: {error}"))?;
                ensure(read == app.options && kept, || format!("Save Settings: the icon says {read:?}, DONOTWAIT kept: {kept}; status: {}", app.status))?;
                "Save Settings wrote 4 tool types and kept the icon's own"
            }
            None => {
                ghosted(panel, &[Menu::SaveSettings], true, "no icon.library")?;
                "Save Settings ghosted without icon.library"
            }
        };

        // Quit asks only about bindings that were not saved.
        ensure(pick(app, panel, &[Menu::Quit]) == Some(Flow::Quit) && script(app).asked.len() == 1, || "Quit with nothing to save asked, or did not quit".into())?;
        app.add_binding("ctrl alt y", Action::Insert("y".into())).map_err(|_| "no binding for the test")?;
        ensure(pick(app, panel, &[Menu::Quit]).is_none() && script(app).asked.len() == 2 && app.dirty, || "Quit, cancelled, quit or did not ask".into())?;
        script(app).answer = 2;
        ensure(pick(app, panel, &[Menu::Quit]) == Some(Flow::Quit) && app.dirty, || "Quit, discarding, did not quit or saved".into())?;
        script(app).answer = 1;
        ensure(pick(app, panel, &[Menu::Quit]) == Some(Flow::Quit) && !app.dirty && saved(CONFIG)?.len() == 6, || "Quit, saving, did not save and quit".into())?;
        ensure(pick(app, panel, &[Menu::Hide]) == Some(Flow::Hide), || "Hide".into())?;

        app.remove_binding(5).map_err(|_| "the test's binding is gone")?;
        app.poll(Some(panel));
        pick(app, panel, &[Menu::Save]);
        ensure(!app.dirty && saved(CONFIG)? == before, || "the bindings are not saved as they were".into())?;
        Ok((settings, shortcut))
    })?;

    // The toggles: two picked in one go, then changed by ARexx and by
    // Exchange, and picked again. Each turn sees the checkmarks the turn
    // before caused.
    let checked = |panel: View<'_, '_, '_, '_>, wanted: &[Menu], when: &str| -> Result<(), String> {
        ensure(panel.strip_attached(), || format!("{when}: no strip"))?;
        let (real, wanted) = (flags_of(panel)?.checked, wanted.iter().fold(0, |bits, item| bits | item.bit()));
        ensure(real == wanted, || format!("{when}: the checkmarks are {real:#x}, wanted {wanted:#x}"))
    };
    turns(shell, |turn, panel| {
        match turn {
            1 => {
                app.poll(Some(panel));
                checked(panel, &[Menu::Enabled], "at the start")?;
                panel.chain(Menu::Enabled, Some(Menu::Popup));
                pick(app, panel, &[Menu::Enabled]);
                panel.chain(Menu::Enabled, None);
                ensure(!app.enabled && app.options.popup, || "Enabled? and Popup at Start?, picked in one go, did not both toggle".into())?;
            }
            2 => {
                checked(panel, &[Menu::Popup], "after both were picked")?;
                ensure(app.execute("ENABLE").0 == Ok(None), || "ENABLE".into())?;
                app.poll(Some(panel));
            }
            3 => {
                checked(panel, &[Menu::Enabled, Menu::Popup], "after ARexx ENABLE")?;
                app.cx_event(CxEvent::Command(t::CXCMD_DISABLE), Some(panel));
                app.poll(Some(panel));
            }
            4 => {
                checked(panel, &[Menu::Popup], "after Exchange disabled the commodity")?;
                pick(app, panel, &[Menu::Enabled]);
                pick(app, panel, &[Menu::Popup]);
                ensure(app.enabled && !app.options.popup, || "the toggles did not toggle back".into())?;
            }
            _ => {
                checked(panel, &[Menu::Enabled], "at the end")?;
                return Ok(true);
            }
        }
        ensure(panel.stopping(), || format!("turn {turn}: a checkmark to change did not stop the panel"))?;
        Ok(false)
    })?;
    ensure(app.bindings == before && !app.dirty && app.options.config == CONFIG, || "the bindings are not as they were".into())?;
    Ok(format!(
        "items ghosted and back with the selection, the unsaved changes, Undo and Capture; Add, Undo twice, Erase, Save, Save As, Open (and cancelled), Test, Capture, About (name and version), Quit (clean, cancelled, discarded, saved), Hide; {settings}; {shortcut}; Enabled? and Popup at Start? picked in one go, then their checkmarks followed ARexx ENABLE, Exchange's disable and two more picks"
    ))
}

/// Sends a command to the port HOTKEYS from the second port, lets the
/// program answer, and takes the reply.
fn ask(app: &mut App<'_>, client: &RexxClient<'_>, command: &str) -> Result<(RexxOutcome, Option<Flow>), String> {
    client.send(PORT_NAME, &config::to_latin1(command)).map_err(|error| format!("{command}: not sent: {error:?}"))?;
    let flow = app.poll(None);
    let outcome = client.next_reply().ok_or_else(|| format!("{command}: no reply"))?;
    Ok((outcome, flow))
}

fn result_of(app: &mut App<'_>, client: &RexxClient<'_>, command: &str) -> Result<String, String> {
    let (outcome, _) = ask(app, client, command)?;
    ensure(outcome.rc == 0, || format!("{command}: rc {} ({})", outcome.rc, outcome.secondary))?;
    Ok(from_latin1(&outcome.result.unwrap_or_default()))
}

fn arexx(libs: &Libs, app: &mut App<'_>, client: &RexxClient<'_>) -> Step {
    ensure(result_of(app, client, "VERSION")? == VERSION, || "VERSION".into())?;
    let list = result_of(app, client, "list")?;
    ensure(list.lines().count() == 5 && list.starts_with("1 \"ctrl alt t\" run Echo"), || format!("LIST: {list:?}"))?;
    result_of(app, client, "ADD \"ctrl alt y\" \"insert say \"\"yes\"\"\"")?;
    let list = result_of(app, client, "LIST")?;
    ensure(list.lines().last() == Some("6 \"ctrl alt y\" insert say \"yes\""), || format!("LIST after ADD: {list:?}"))?;
    result_of(app, client, "REMOVE 6")?;
    ensure(app.bindings.len() == 5, || "REMOVE 6".into())?;
    result_of(app, client, "DISABLE")?;
    ensure(!app.enabled, || "DISABLE".into())?;
    result_of(app, client, "ENABLE")?;
    ensure(app.enabled, || "ENABLE".into())?;
    // Binding 5 sends VERSION to this very port: one program, both ends.
    result_of(app, client, "TRIGGER 5")?;
    ensure(wait_for(libs, 100, || app.poll(None).is_some() || app.last_reply.is_some()), || "TRIGGER 5: no reply to the command it sent".into())?;
    let reply = app.last_reply.take();
    ensure(reply.as_ref().is_some_and(|reply| reply.result.as_deref() == Some(VERSION.as_bytes())), || format!("TRIGGER 5: {reply:?}"))?;
    Ok("VERSION, LIST, ADD, REMOVE, DISABLE, ENABLE and TRIGGER answered with rc 0 and result strings".into())
}

fn arexx_errors(app: &mut App<'_>, client: &RexxClient<'_>) -> Step {
    let cases = [
        ("DANCE", 1),
        ("", 1),
        ("ADD \"ctrl alt q\"", 2),
        ("LIST ALL", 2),
        ("TRIGGER 0", 2),
        ("ADD \"unclosed", 2),
        ("REMOVE 99", 3),
        ("TRIGGER 6", 3),
        ("ADD \"ctrl bogus\" \"run x\"", 4),
        ("ADD \"ctrl alt q\" \"fly away\"", 5),
        // Binding 3 looks for a window "Hotkeys", and the settings window is closed.
        ("TRIGGER 3", 7),
    ];
    for (command, secondary) in cases {
        let (outcome, flow) = ask(app, client, command)?;
        ensure(outcome.rc == 10 && outcome.secondary == secondary && outcome.result.is_none() && flow.is_none(), || format!("{command:?}: rc {} ({}), wanted 10 ({secondary})", outcome.rc, outcome.secondary))?;
    }
    ensure(app.bindings.len() == 5, || "a failed command changed the bindings".into())?;
    Ok(format!("{} bad commands answered with rc 10 and the right secondary code", cases.len()))
}

fn reload(app: &mut App<'_>, client: &RexxClient<'_>) -> Step {
    result_of(app, client, "ADD \"shift f10\" \"insert \\sGr\u{fc}\u{df}e\\n\"")?;
    result_of(app, client, "SAVE")?;
    let saved = std::fs::read(CONFIG).map_err(|error| format!("read {CONFIG}: {error}"))?;
    let (bindings, errors) = config::parse(&from_latin1(&saved));
    ensure(errors.is_empty() && bindings == app.bindings && bindings.len() == 6, || format!("{} bindings read back, errors {errors:?}", bindings.len()))?;
    ensure(bindings[5].action == Action::Insert(" Gr\u{fc}\u{df}e\n".into()), || format!("{:?}", bindings[5].action))?;
    let header = from_latin1(&saved).lines().next().unwrap_or_default().to_string();
    Ok(format!("6 bindings saved and read back the same; header \"{header}\""))
}

/// The real loop, from `Wait` on: a hotkey pressed in the input stream
/// sends QUIT to the program's own port, with the settings window open.
fn event_loop(cx: &Commodities, app: &mut App<'_>) -> Step {
    app.add_binding("ctrl alt q", Action::Rexx { port: "HOTKEYS".into(), command: "QUIT".into() }).map_err(|_| "no hotkey for the test")?;
    app.broker.inject(&[stroke_for(cx, "ctrl alt q")?]);
    app.options.popup = true;
    app.run();
    app.options.popup = false;
    app.poll(None);
    let reply = app.last_reply.take();
    app.remove_binding(6).map_err(|_| "the test's binding is gone")?;
    ensure(reply.as_ref().is_some_and(|reply| reply.rc == 0) && app.pending_replies() == 0, || format!("the reply to QUIT: {reply:?}"))?;
    Ok("window opened, Wait, hotkey, ARexx QUIT to its own port, window closed, loop ended".into())
}

fn help(libs: &Libs, app: &mut App<'_>) -> Step {
    ensure(app.show_help(), || "the guide did not open".into())?;
    let shown = wait_for(libs, 750, || app.poll_help() || !app.help_open());
    let open = app.help_open();
    app.close_help();
    ensure(shown && open, || "the help viewer did not report that it shows the guide".into())?;
    Ok("hotkeys.guide opened by amigaguide.library and closed".into())
}

/// The commodity where the ARexx library is too old or missing: hotkeys
/// work, there is no port, and rexx actions say why they fail.
fn without_arexx(libs: &Libs, strings: &Strings<'_>, options: &Options, cx: &Commodities) -> Step {
    std::fs::write(CONFIG, BINDINGS).map_err(|error| format!("write {CONFIG}: {error}"))?;
    let options = Options { config: CONFIG.into(), popup: false, ..options.clone() };
    let mut app = App::start_with(libs, strings, options, None).map_err(|error| error.to_string())?;
    ensure(app.bindings.len() == 5, || format!("{} of 5 bindings loaded", app.bindings.len()))?;
    ensure(libs.exec.FindPort(PORT_NAME).is_none(), || "a port HOTKEYS without ARexx".into())?;
    let refused = app.perform(&Action::Rexx { port: "HOTKEYS".into(), command: "VERSION".into() });
    ensure(refused.as_ref().is_err_and(|error| error.starts_with("no ARexx")), || format!("a rexx action: {refused:?}"))?;
    hotkey_runs(libs, cx, &mut app)?;
    ensure(app.poll(None).is_none() && app.pending_replies() == 0, || "an event nobody caused".into())?;
    Ok("hotkeys work, no port, rexx actions refused with the reason".into())
}

/// One more start, use and stop, with the free memory compared.
fn memory(libs: &Libs, strings: &Strings<'_>, options: &Options, cx: &Commodities, rexx: &Rexxsyslib) -> Step {
    let cycle = || -> Result<(), String> {
        std::fs::write(CONFIG, BINDINGS).map_err(|error| format!("write {CONFIG}: {error}"))?;
        let options = Options { config: CONFIG.into(), popup: false, ..options.clone() };
        let mut app = App::start(libs, strings, options).map_err(|error| error.to_string())?;
        let client = RexxClient::new(rexx, &libs.exec).ok_or("no port")?;
        app.with_shell(|app, shell| {
            // The window is resized as well: its gadgets are freed and made again.
            let least = shell.min_size();
            for more in [24, 0, 12] {
                size_to(libs, shell, Size { w: least.w + more, h: least.h + more / 2 })?;
            }
            once(shell, |panel| {
                app.panel_event(panel, PanelEvent::Used(Control::Capture, 0));
                app.broker.inject(&[stroke_for(cx, "ctrl alt k")?]);
                wait_for(libs, 100, || {
                    app.poll(Some(panel));
                    !panel.text(Control::Hotkey).is_empty()
                });
                // A menu command, and a checkmark by another route.
                panel.pick(menu_number(Menu::Popup));
                app.poll(Some(panel));
                result_of(app, &client, "ADD \"ctrl alt y\" \"insert yes\"")?;
                result_of(app, &client, "TRIGGER 5")?;
                wait_for(libs, 100, || app.poll(Some(panel)).is_some() || app.last_reply.is_some());
                result_of(app, &client, "REMOVE 6")?;
                result_of(app, &client, "DISABLE")?;
                result_of(app, &client, "SAVE")?;
                // The commands were answered without the window; now it is told.
                app.poll(Some(panel));
                Ok(())
            })?;
            // The strip is taken off and put back with the two checkmarks changed.
            once(shell, |panel| ensure(flags_of(panel)?.checked == Menu::Popup.bit(), || "the checkmarks did not follow".into()))
        })
        .map_err(|error| format!("{error:?}"))?
    };
    // The first cycle after the tests settles what the system keeps for itself.
    cycle()?;
    libs.dos.Delay(50);
    let before = libs.exec.AvailMem(t::MEMF_ANY);
    cycle()?;
    libs.dos.Delay(25);
    let after = libs.exec.AvailMem(t::MEMF_ANY);
    let lost = i64::from(before) - i64::from(after);
    ensure(lost < 4096, || format!("{lost} bytes less free after a start, use and stop"))?;
    Ok(format!("a start, use with 3 resizes of the window and 2 checkmarks changed, and stop left {lost} bytes less free ({after} free)"))
}
