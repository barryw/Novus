//! `--selftest`: the program's own code paths, run without a user. Pictures
//! are made in memory, written and read back through iffparse.library, shown
//! on real screens and read back from the display, scrolled by synthetic
//! events, loaded again through datatypes.library, and damaged on purpose.
//! On every screen the menus are attached and each command is driven
//! through the handler a menu selection reaches.

use crate::display::{self, Event, Shown};
use crate::ilbm::{self, BMHD, BODY, CMAP, EXTRA_HALFBRITE, HAM, Header, ILBM, Masking, Picture};
use crate::menu::Command;
use crate::session::{self, Context, Ended, Flow, Opened, Ui};
use crate::sys::Sys;
use crate::{datatype, iff, legible};
use amiga_sys::Iffparse;
use amiga_sys::dos::OpenMode;
use amiga_sys::intuition::FULLMENUNUM;
use amiga_sys::types as t;
use std::ffi::CStr;
use std::process::ExitCode;

const SAVED: &CStr = c"RAM:iffview-selftest.iff";
const GRABBED: &CStr = c"RAM:iffview-selftest-grab.iff";
const DAMAGED: &CStr = c"RAM:iffview-selftest-bad.iff";

type Step<T = ()> = Result<T, String>;

macro_rules! ensure {
    ($condition:expr, $($why:tt)+) => {
        if !$condition {
            return Err(format!($($why)+));
        }
    };
}

struct Case {
    name: &'static str,
    width: u16,
    height: u16,
    planes: u8,
    camg: Option<u32>,
}

const CASES: [Case; 7] = [
    Case { name: "1 plane 37x21", width: 37, height: 21, planes: 1, camg: None },
    Case { name: "4 planes 320x200", width: 320, height: 200, planes: 4, camg: Some(0) },
    Case { name: "5 planes 123x67", width: 123, height: 67, planes: 5, camg: None },
    Case { name: "half-brite 64x40", width: 64, height: 40, planes: 6, camg: Some(EXTRA_HALFBRITE) },
    Case { name: "hold-and-modify 81x50", width: 81, height: 50, planes: 6, camg: Some(HAM) },
    Case { name: "2 planes 400x300", width: 400, height: 300, planes: 2, camg: Some(0) },
    Case { name: "8 planes 61x33", width: 61, height: 33, planes: 8, camg: None },
];

struct Test<'a> {
    sys: Sys<'a>,
    steps: usize,
    skipped: usize,
}

impl Test<'_> {
    fn ok(&mut self, what: &str, detail: impl std::fmt::Display) {
        self.steps += 1;
        println!("ok   {what}: {detail}");
    }

    fn skip(&mut self, what: &str, why: &str) {
        self.skipped += 1;
        println!("skip {what}: {why}");
    }
}

pub fn run(sys: Sys<'_>) -> ExitCode {
    let mut test = Test { sys, steps: 0, skipped: 0 };
    let result = all(&mut test);
    for name in [SAVED, GRABBED, DAMAGED] {
        // The files are gone already unless a step failed half way.
        let _ = sys.dos.DeleteFile(name);
    }
    match result {
        Ok(()) => {
            println!("PASS selftest ({} steps, {} skipped)", test.steps, test.skipped);
            ExitCode::SUCCESS
        }
        Err(why) => {
            println!("FAIL selftest: {why}");
            ExitCode::from(20)
        }
    }
}

fn all(test: &mut Test<'_>) -> Step {
    let sys = test.sys;
    println!(
        "iffview selftest: graphics {}, intuition {}, gadtools {}, iffparse {}, asl {}, datatypes {}",
        sys.gfx.version(),
        sys.intuition.version(),
        sys.gadtools.version(),
        sys.iffparse.map_or("none".to_string(), |library| library.version().to_string()),
        sys.asl.map_or("none".to_string(), |library| library.version().to_string()),
        sys.datatypes.map_or("none".to_string(), |library| library.version().to_string()),
    );
    for case in &CASES {
        ensure!(!sys.interrupted(), "interrupted");
        let picture = ilbm::test_picture(case.width, case.height, case.planes, case.camg).map_err(|error| format!("{}: {error}", case.name))?;
        one_case(test, case, &made(picture, case.name)).map_err(|why| format!("{}: {why}", case.name))?;
    }
    no_picture(test).map_err(|why| format!("no picture: {why}"))?;
    rounds(test).map_err(|why| format!("rounds: {why}"))?;
    match (sys.iffparse, sys.asl) {
        (Some(iffparse), Some(_)) => pictures(test, iffparse).map_err(|why| format!("pictures: {why}"))?,
        _ => test.skip("pictures", "no iffparse.library or no asl.library: Open... is ghosted, no picture follows another"),
    }
    match sys.iffparse {
        Some(iffparse) => damaged_files(test, iffparse)?,
        None => test.skip("damaged files", "no iffparse.library"),
    }
    match datatype::requester_available(&sys) {
        Some(available) => {
            ensure!(available, "asl: no file requester");
            test.ok("asl", "file requester allocated and freed (showing it needs a user)");
        }
        None => test.skip("asl", "no asl.library"),
    }
    ensure!(crate::same_name(&sys, c"RAM:Picture.IFF", c"ram:picture.iff") && !crate::same_name(&sys, c"RAM:a.iff", c"RAM:b.iff"), "utility: Stricmp compares names wrongly");
    test.ok("utility", "file names compare without case");
    Ok(())
}

/// A picture made in memory, as one that was opened.
fn made(picture: Picture, name: &str) -> Opened {
    Opened { header: picture.header, picture, name: name.to_string(), kind: "test picture".to_string(), file_size: None, body_size: None }
}

fn script() -> Ui {
    Ui::Script { files: Vec::new(), told: Vec::new() }
}

/// The messages a scripted user was shown.
fn told(ui: &Ui) -> &[String] {
    match ui {
        Ui::Script { told, .. } => told,
        Ui::User => &[],
    }
}

/// Gives a scripted user the file name to answer the next requester with.
fn offer(ui: &mut Ui, name: &CStr) {
    if let Ui::Script { files, .. } = ui {
        files.push(name.to_owned());
    }
}

/// What a menu selection of this one item does: the event Intuition's
/// message becomes, through the handler the event loop calls.
fn pick(shown: &mut Shown<'_>, context: &mut Context<'_>, command: Command) -> Flow {
    session::handle(shown, context, Event::Menu(command.number()))
}

fn goes_on(flow: Flow) -> bool {
    matches!(flow, Flow::Continue)
}

/// True if the command's item is not ghosted, read from the item itself.
fn enabled(shown: &Shown<'_>, command: Command) -> Step<bool> {
    let flags = shown.flags(command).ok_or_else(|| format!("{command:?} has no item"))?;
    Ok(flags & t::ITEMENABLED as u16 != 0)
}

fn checked(shown: &Shown<'_>) -> Step<bool> {
    let flags = shown.flags(Command::TitleBar).ok_or("Title Bar? has no item")?;
    Ok(flags & t::CHECKED as u16 != 0)
}

fn one_case(test: &mut Test<'_>, case: &Case, opened: &Opened) -> Step {
    let (sys, picture) = (test.sys, &opened.picture);
    if let Some(iffparse) = sys.iffparse {
        let body = iff::save(&sys, iffparse, SAVED, picture).map_err(|error| format!("save: {error}"))?;
        let loaded = iff::load(&sys, iffparse, SAVED).map_err(|error| format!("reload: {error}"))?;
        ensure!(loaded.picture == *picture, "the reloaded picture differs from the one saved");
        ensure!(loaded.body_size == body && loaded.header == picture.header, "the reloaded header or body size differs");
        let unpacked = case.height as usize * case.planes as usize * picture.header.row_bytes();
        test.ok(case.name, format_args!("saved and reloaded bit for bit, body {body} of {unpacked} bytes, file {} bytes", loaded.file_size));
        if case.planes == 5 {
            let read = session::open(&sys, SAVED)?;
            println!("{}", session::information(&sys, &read));
        }
    } else {
        test.skip(case.name, "no iffparse.library: not saved and reloaded");
    }

    match display::show(sys, Some(picture), false, |shown| displayed(test, case, opened, shown)) {
        Ok(checked) => checked?,
        // The original and enhanced chip sets show six planes at most.
        Err(error @ display::Error::TooDeep { .. }) if case.planes > 6 => test.ok(case.name, format_args!("refused: {error}")),
        Err(error) => return Err(format!("show: {error}")),
    }

    if case.planes == 5 || case.planes == 4 {
        match (sys.datatypes, sys.iffparse) {
            (Some(_), Some(_)) => {
                let loaded = datatype::load(&sys, SAVED).map_err(|error| format!("datatypes: {error}"))?;
                ensure!(loaded.picture.same_pixels(picture), "datatypes.library decoded different pixels");
                ensure!(loaded.picture.palette == picture.palette, "datatypes.library gave different colours");
                test.ok(case.name, format_args!("datatypes.library ({}) decoded the same pixels and {} colours, mode {}", loaded.kind, loaded.picture.palette.len(), loaded.picture.camg.map_or("none".to_string(), |mode| format!("{mode:#x}"))));
            }
            _ => test.skip(case.name, "no datatypes.library 39 or no iffparse.library: data type not tried"),
        }
    }
    if sys.iffparse.is_some() {
        sys.dos.DeleteFile(SAVED).map_err(|error| format!("delete: {error}"))?;
    }
    Ok(())
}

/// The checks made while a picture is on its screen.
fn displayed(test: &mut Test<'_>, case: &Case, opened: &Opened, shown: &mut Shown<'_>) -> Step {
    let (sys, picture) = (test.sys, &opened.picture);
    let (wide, tall) = (case.width as i32, case.height as i32);
    let screen = shown.layout.screen;

    // The colours the screen shows are the picture's, to the four bits every chip set has.
    ensure!(shown.colours == picture.registers(), "{} colour registers loaded, the picture uses {}", shown.colours, picture.registers());
    let palette = shown.palette(shown.colours);
    let same_colours = palette.len() == shown.colours && palette.iter().zip(&picture.palette).all(|(shown, wanted)| shown.map(|part| part >> 4) == wanted.map(|part| part >> 4));
    ensure!(same_colours, "the screen's colours differ from the picture's: {:?}", &palette[..palette.len().min(4)]);

    // The pixels the display has are the picture's: all of a small picture, a grid of a large one.
    let all = wide * tall <= 10_000;
    let mut read = 0;
    for y in (0..tall).filter(|y| all || y % 5 == 0 || *y == tall - 1) {
        for x in (0..wide).filter(|x| all || x % 7 == 0 || *x == wide - 1) {
            if let Some((sx, sy)) = shown.layout.on_screen(x, y) {
                let (pen, wanted) = (shown.pixel(sx, sy), picture.pixel(x as usize, y as usize) as u32);
                ensure!(pen == Some(wanted), "ReadPixel at ({sx}, {sy}) is {pen:?}, the picture has {wanted} at ({x}, {y})");
                read += 1;
            }
        }
    }
    if shown.layout.on_screen(0, 0) != Some((0, 0)) {
        ensure!(shown.pixel(0, 0) == Some(0), "the screen is not clear beside the picture");
    }
    sys.dos.Delay(25);
    test.ok(case.name, format_args!("shown on {} (from {}), {}x{} screen, {} colours, {read} pixels read back", shown.mode.name, shown.mode.source, screen.0, screen.1, shown.colours));

    // What `--save` and `Save As...` write: the screen's own bitmap and colours.
    let grabbed = shown.grab().map_err(|error| format!("grab: {error}"))?;
    let rect = shown.layout.visible();
    if rect.size == (wide, tall) {
        ensure!(grabbed.same_pixels(picture), "the screen's bitmap differs from the picture");
    } else {
        let same = (0..rect.size.1).step_by(3).all(|y| (0..rect.size.0).step_by(3).all(|x| grabbed.pixel(x as usize, y as usize) == picture.pixel((x + rect.source.0) as usize, (y + rect.source.1) as usize)));
        ensure!(same, "the visible part of the screen's bitmap differs from the picture");
    }
    ensure!(grabbed.camg == Some(shown.mode.id) && grabbed.palette == palette, "the grabbed picture has the wrong mode or colours");
    if let Some(iffparse) = sys.iffparse {
        iff::save(&sys, iffparse, GRABBED, &grabbed).map_err(|error| format!("save of the screen: {error}"))?;
        let loaded = iff::load(&sys, iffparse, GRABBED).map_err(|error| format!("reload of the screen: {error}"))?;
        ensure!(loaded.picture == grabbed, "the saved screen reloads differently");
        sys.dos.DeleteFile(GRABBED).map_err(|error| format!("delete: {error}"))?;
        test.ok(case.name, format_args!("screen bitmap {}x{} grabbed, saved and reloaded bit for bit", grabbed.header.width, grabbed.header.height));
    } else {
        test.ok(case.name, format_args!("screen bitmap {}x{} grabbed, equal to the picture", grabbed.header.width, grabbed.header.height));
    }

    input(test, case, opened, shown)?;
    menus(test, case, opened, &grabbed, shown)
}

/// Input: the messages Intuition would send, through the same translation
/// and handler, with the menu strip attached as in the real loop.
fn input(test: &mut Test<'_>, case: &Case, opened: &Opened, shown: &mut Shown<'_>) -> Step {
    let (sys, picture) = (test.sys, &opened.picture);
    let (wide, tall) = (case.width as i32, case.height as i32);
    let screen = shown.layout.screen;
    let mut ui = script();
    let context = &mut Context { ui: &mut ui, current: Some(opened) };
    let key = |code: u32, qualifier: u32| display::translate(t::IDCMP_RAWKEY, code as u16, qualifier as u16, screen);
    ensure!(key(t::CURSORDOWN | t::IECODE_UP_PREFIX, 0) == Event::Ignore, "a key release is not ignored");
    let limit = shown.layout.limit();
    let mut act = |shown: &mut Shown<'_>, event: Event| goes_on(session::handle(shown, context, event));
    ensure!(act(shown, Event::Ignore), "an ignored event ends the show");
    if limit != (0, 0) {
        let corner = |shown: &Shown<'_>| shown.pixel(0, 0) == Some(picture.pixel(shown.layout.origin.0 as usize, shown.layout.origin.1 as usize) as u32);
        ensure!(act(shown, key(t::CURSORDOWN, 0)) && shown.layout.origin == (0, limit.1.min(16)) && corner(shown), "cursor down does not scroll");
        ensure!(act(shown, key(t::CURSORRIGHT, t::IEQUALIFIER_LSHIFT)) && shown.layout.origin.0 == limit.0 && corner(shown), "shift cursor right does not scroll to the edge");
        ensure!(act(shown, key(t::CURSORDOWN, t::IEQUALIFIER_RSHIFT)) && shown.layout.origin == limit && corner(shown), "shift cursor down does not scroll to the end");
        let last = shown.layout.on_screen(wide - 1, tall - 1);
        ensure!(last.is_some_and(|(x, y)| shown.pixel(x, y) == Some(picture.pixel(wide as usize - 1, tall as usize - 1) as u32)), "the last pixel is not shown after scrolling to the end");
        ensure!(act(shown, key(t::CURSORLEFT, 0)) && shown.layout.origin.0 == (limit.0 - 16).max(0) && corner(shown), "cursor left does not scroll");
        ensure!(act(shown, key(t::CURSORUP, t::IEQUALIFIER_LSHIFT)) && shown.layout.origin.1 == 0 && corner(shown), "shift cursor up does not scroll to the top");
        ensure!(act(shown, key(t::CURSORLEFT, t::IEQUALIFIER_LSHIFT)) && shown.layout.origin == (0, 0) && corner(shown), "shift cursor left does not scroll back");
    } else {
        ensure!(act(shown, key(t::CURSORDOWN, 0)) && shown.layout.origin == (0, 0), "a picture that fits its screen scrolls");
    }
    for (class, code) in [(t::IDCMP_VANILLAKEY, 27), (t::IDCMP_VANILLAKEY, b'q' as u32), (t::IDCMP_MOUSEBUTTONS, t::SELECTDOWN), (t::IDCMP_CLOSEWINDOW, 0)] {
        let event = display::translate(class, code as u16, 0, screen);
        ensure!(event == Event::Quit && matches!(session::handle(shown, context, event), Flow::Quit), "event {class:#x}/{code} does not quit");
    }
    if limit != (0, 0) {
        sys.dos.Delay(10);
        test.ok(case.name, format_args!("scrolled with cursor key events to ({}, {}) and back; the display followed", limit.0, limit.1));
    }
    // Only a press of the left button quits: the right one belongs to the menus.
    for code in [t::SELECTUP, t::MENUDOWN, t::MENUUP, t::MIDDLEDOWN] {
        ensure!(display::translate(t::IDCMP_MOUSEBUTTONS, code as u16, 0, screen) == Event::Ignore, "mouse button code {code} is not ignored");
    }
    // The real loop: Ctrl-C, raised for this task itself, ends it.
    sys.exec.SetSignal(t::SIGBREAKF_CTRL_C, t::SIGBREAKF_CTRL_C);
    let ended = session::run(shown, context);
    sys.exec.SetSignal(0, t::SIGBREAKF_CTRL_C);
    ensure!(matches!(ended, Flow::Break), "the event loop does not end on Ctrl-C");
    Ok(())
}

/// The pens of a screen's menus, read back from its `DrawInfo`, and the
/// colours they show, read back from its colour map: the bar's titles are
/// in another pen than the bar, as far apart as a text needs wherever the
/// screen's colours are that far apart at all. What it says is what was
/// read; nobody has seen the menus.
fn menu_pens(shown: &Shown<'_>) -> Step<String> {
    let pens = shown.pens;
    ensure!(pens.bar != pens.bar_text, "the menu bar and its titles are both in pen {}", pens.bar);
    // On a screen without a picture the pens and the colours are the system's.
    let palette = shown.palette(if shown.has_picture() { shown.colours } else { 4 });
    let apart = legible::contrast(&palette, pens.bar_text, pens.bar);
    ensure!(apart == pens.contrast, "the menu pens are {apart} apart, not the {} the program says", pens.contrast);
    let bright: Vec<u32> = palette.iter().map(|colour| legible::brightness(*colour)).collect();
    let most = bright.iter().max().unwrap_or(&0) - bright.iter().min().unwrap_or(&0);
    ensure!(apart >= legible::READABLE.min(most), "the menu bar's pens {} and {} are {apart} of 255 apart; the screen's colours are up to {most} apart", pens.bar_text, pens.bar);
    Ok(format!("bar titles in pen {} on bar pen {}, {apart} of 255 apart{}", pens.bar_text, pens.bar, if apart < legible::READABLE { " (all the colours allow)" } else { "" }))
}

/// The screen's title bar, which Intuition draws in the pens the menu bar
/// gets, read back from the screen's bitmap while it is shown: most of it
/// is in the bar's pen, and the title is written in the pen of the bar's
/// titles.
fn title_bar_pixels(shown: &Shown<'_>) -> Step<String> {
    let (pens, counts) = (shown.pens, shown.bar_pixels().map_err(|error| format!("the title bar's pixels: {error}"))?);
    let count = |pen: usize| counts.get(pen).copied().unwrap_or(0);
    let ground = (0..counts.len()).max_by_key(|pen| counts[*pen]).unwrap_or(0);
    ensure!(ground == pens.bar && count(pens.bar_text) > 0, "the title bar is mostly pen {ground} and has {} pixels of pen {}; the bar pen is {}: {counts:?}", count(pens.bar_text), pens.bar_text, pens.bar);
    Ok(format!("title bar read back: {} pixels of bar pen {}, {} of text pen {}", count(pens.bar), pens.bar, count(pens.bar_text), pens.bar_text))
}

/// The menus of a screen that shows a picture: every item where its menu
/// number says, each command through the handler of a menu selection, the
/// ghosting and the checkmark following the program's state.
fn menus(test: &mut Test<'_>, case: &Case, opened: &Opened, grabbed: &Picture, shown: &mut Shown<'_>) -> Step {
    let (sys, picture, pens) = (test.sys, &opened.picture, shown.pens);
    let (limit, centre) = (shown.layout.limit(), shown.layout.centre());
    let (files, copies) = (sys.asl.is_some(), sys.iffparse.is_some_and(|iffparse| iffparse.OpenClipboard(t::PRIMARY_CLIP as u8).is_some()));
    // What is not ghosted, worked out here from what the system has.
    let expected = |command: Command, origin: (i32, i32)| match command {
        Command::Open => files,
        Command::SaveAs => files && sys.iffparse.is_some(),
        Command::Copy => copies,
        Command::TopLeft => origin != (0, 0),
        Command::Centre => origin != centre,
        Command::About | Command::Quit | Command::Information | Command::TitleBar => true,
    };
    let follows = |shown: &Shown<'_>| -> Step {
        for command in Command::ALL {
            let (is, wanted) = (enabled(shown, command)?, expected(command, shown.layout.origin));
            ensure!(is == wanted, "{command:?} is {} at {:?}", if is { "not ghosted" } else { "ghosted" }, shown.layout.origin);
        }
        Ok(())
    };
    let mut ui = script();
    let context = &mut Context { ui: &mut ui, current: Some(opened) };

    // The strip as it is attached.
    for command in Command::ALL {
        let item = shown.item(command.number()).ok_or_else(|| format!("the menu number of {command:?} reaches no item"))?;
        ensure!(Command::from_user_data(item.user_data()) == Some(command), "the menu number of {command:?} reaches another item");
        if let Some(pen) = pens.text {
            let written = item.text_pen();
            ensure!(written == Some(pen), "{command:?} is written in pen {written:?}, not the pen {pen} asked for");
        }
    }
    follows(shown)?;
    ensure!(shown.item(FULLMENUNUM(0, 1, t::NOSUB as u16)).is_some_and(|bar| bar.user_data() == 0), "the first bar of Project is not where it should be");
    let beyond = [t::MENUNULL as u16, FULLMENUNUM(3, 0, t::NOSUB as u16), FULLMENUNUM(0, 7, t::NOSUB as u16), FULLMENUNUM(1, 1, t::NOSUB as u16), FULLMENUNUM(2, 0, 0)];
    ensure!(beyond.iter().all(|number| shown.item(*number).is_none()), "a menu number beyond the menus reaches an item");
    let toggle = shown.flags(Command::TitleBar).unwrap_or(0) as u32;
    ensure!(toggle & t::CHECKIT != 0 && toggle & t::MENUTOGGLE != 0 && toggle & t::CHECKED == 0, "Title Bar? is not an unchecked toggle: flags {toggle:#x}");
    let ghosted = Command::ALL.into_iter().filter(|command| !expected(*command, (0, 0))).count();
    // A picture's screen has the pens this program chose, and its items are written in the pen of the bar's titles.
    ensure!(pens.text.is_some_and(|pen| pen as usize == pens.bar_text), "the items are in pen {:?}, the bar's titles in pen {}", pens.text, pens.bar_text);
    let look = menu_pens(shown)?;
    let information = if shown.fit(&session::information(&sys, opened)).is_some() { "this screen" } else { "the public screen, too long for this one" };
    test.ok(case.name, format_args!("menu strip attached: 9 items at their menu numbers, {ghosted} ghosted; items and {look}; requesters on {}, Information... on {information}", if pens.readable { "this screen" } else { "the public screen" }));

    // Each command, as a menu selection of its item.
    let before = told(context.ui).len();
    let mut did = Vec::new();
    ensure!(goes_on(pick(shown, context, Command::About)), "About... ends the show");
    ensure!(told(context.ui).last().is_some_and(|text| text.contains(concat!("iffview ", env!("CARGO_PKG_VERSION"))) && text.contains(&opened.name)), "About... does not show the version and the picture");
    ensure!(goes_on(pick(shown, context, Command::Information)), "Information... ends the show");
    ensure!(told(context.ui).last().is_some_and(|text| text.contains("Planes") && text.contains("Display")), "Information... does not show the report");
    did.push("About... and Information... shown");

    if limit != (0, 0) {
        ensure!(goes_on(pick(shown, context, Command::Centre)) && shown.layout.origin == centre, "Show Centre does not scroll to the centre");
        follows(shown)?;
        ensure!(enabled(shown, Command::TopLeft)? && !enabled(shown, Command::Centre)?, "the scroll items do not follow the centre");
        ensure!(goes_on(pick(shown, context, Command::TopLeft)) && shown.layout.origin == (0, 0), "Show Top Left does not scroll back");
        follows(shown)?;
        ensure!(goes_on(session::handle(shown, context, Event::Scroll(16, 0))) && enabled(shown, Command::TopLeft)?, "Show Top Left stays ghosted after a cursor key");
        ensure!(goes_on(session::handle(shown, context, Event::Scroll(-16, 0))) && !enabled(shown, Command::TopLeft)?, "Show Top Left is not ghosted again at the top left");
        did.push("scroll items scroll, and are ghosted and woken as the picture moves");
    } else {
        ensure!(goes_on(pick(shown, context, Command::Centre)) && goes_on(pick(shown, context, Command::TopLeft)) && shown.layout.origin == (0, 0), "a ghosted scroll item scrolls");
        ensure!(!enabled(shown, Command::TopLeft)? && !enabled(shown, Command::Centre)?, "a picture that fits has scroll items");
        did.push("scroll items ghosted, the picture fits");
    }

    match (expected(Command::SaveAs, (0, 0)), sys.iffparse) {
        (true, Some(iffparse)) => {
            offer(context.ui, GRABBED);
            ensure!(goes_on(pick(shown, context, Command::SaveAs)), "Save As... ends the show");
            let saved = iff::load(&sys, iffparse, GRABBED).map_err(|error| format!("Save As... wrote a file that does not load: {error}"))?;
            ensure!(saved.picture == *grabbed, "Save As... wrote another picture than the screen shows");
            sys.dos.DeleteFile(GRABBED).map_err(|error| format!("delete: {error}"))?;
            did.push("Save As... wrote the screen");
        }
        _ => {
            offer(context.ui, GRABBED);
            ensure!(goes_on(pick(shown, context, Command::SaveAs)) && sys.dos.DeleteFile(GRABBED).is_err(), "a ghosted Save As... writes a file");
            did.push("Save As... ghosted and idle");
        }
    }
    match sys.iffparse.filter(|_| copies) {
        Some(iffparse) => {
            ensure!(goes_on(pick(shown, context, Command::Copy)), "Copy ends the show");
            let pasted = iff::clipboard_picture(&sys, iffparse).map_err(|error| format!("the clipboard after Copy: {error}"))?;
            ensure!(pasted == *grabbed, "Copy put another picture on the clipboard than the screen shows");
            did.push("Copy put the screen on the clipboard");
        }
        None => {
            ensure!(goes_on(pick(shown, context, Command::Copy)), "a ghosted Copy ends the show");
            did.push("Copy ghosted and idle");
        }
    }
    ensure!(told(context.ui).len() == before + 2, "a command complained: {:?}", told(context.ui).last());

    if files {
        if sys.iffparse.is_some() {
            offer(context.ui, SAVED);
            match pick(shown, context, Command::Open) {
                Flow::Replace(other) => ensure!(other.picture == *picture && other.name == SAVED.to_string_lossy(), "Open... read another picture than the file holds"),
                _ => return Err("Open... does not replace the picture".to_string()),
            }
        }
        offer(context.ui, DAMAGED);
        ensure!(goes_on(pick(shown, context, Command::Open)) && told(context.ui).last().is_some_and(|text| text.contains("iffview-selftest-bad")), "Open... of a missing file does not say so and go on");
        did.push("Open... read a file and refused a missing one");
    } else {
        offer(context.ui, SAVED);
        ensure!(goes_on(pick(shown, context, Command::Open)), "a ghosted Open... opens");
        did.push("Open... ghosted and idle");
    }
    ensure!(goes_on(session::handle(shown, context, Event::Menu(t::MENUNULL as u16))), "leaving the menus without a pick ends the show");
    // After the requesters, which were other windows and some on another screen, the menus are this window's again.
    sys.dos.Delay(10);
    ensure!(shown.window().flags() & t::WFLG_WINDOWACTIVE != 0, "the window is not the active one after its requesters");
    // The click that makes the window active is not a click on the picture; the next one is.
    let click = |shown: &mut Shown<'_>, time| shown.received(t::IDCMP_MOUSEBUTTONS, t::SELECTDOWN as u16, 0, time);
    ensure!(shown.received(t::IDCMP_ACTIVEWINDOW, 0, 0, (7, 70)) == Event::Ignore && click(shown, (7, 70)) == Event::Ignore, "the click that activates the window quits");
    ensure!(click(shown, (7, 90)) == Event::Quit && shown.received(t::IDCMP_MENUPICK, t::MENUNULL as u16, 0, (7, 70)) == Event::Menu(t::MENUNULL as u16), "a click on the picture does not quit");
    ensure!(matches!(pick(shown, context, Command::Quit), Flow::Quit), "Quit does not quit");
    test.ok(case.name, format_args!("menu commands: {}; Quit quits", did.join("; ")));

    // Two items picked in one go: Intuition chains them, and both are carried out.
    let before = told(context.ui).len();
    ensure!(shown.chain(Command::About, Some(Command::Information)), "the items cannot be chained");
    ensure!(goes_on(pick(shown, context, Command::About)), "a chained pick ends the show");
    let both = told(context.ui);
    ensure!(both.len() == before + 2 && both[before].contains("iffview ") && both[before + 1].contains("Planes"), "a pick of two items carried out {} of them", both.len() - before);
    ensure!(shown.chain(Command::About, None), "the chain cannot be ended");
    ensure!(goes_on(pick(shown, context, Command::About)) && told(context.ui).len() == before + 3, "a single pick after a chained one carried out more than one");

    // The checkmark follows the T key, which the menus know nothing of, and the screen follows the checkmark.
    let mut bar = String::new();
    for on in [true, false] {
        ensure!(goes_on(session::handle(shown, context, Event::TitleBar)) && shown.title_bar == on, "the T key does not switch the title bar {}", if on { "on" } else { "off" });
        if on {
            bar = title_bar_pixels(shown)?;
        }
        // With the title bar over the picture, what is saved is still the picture.
        ensure!(shown.grab().is_ok_and(|again| again == *grabbed), "the screen grabbed with the title bar {} differs", if on { "on" } else { "off" });
        ensure!(checked(shown)? == on, "the checkmark of Title Bar? did not follow the T key");
        // A pick of the item: the handler takes the state from the checkmark Intuition keeps.
        ensure!(goes_on(pick(shown, context, Command::TitleBar)) && shown.title_bar == on, "a pick of Title Bar? does not follow its checkmark");
        follows(shown)?;
        sys.dos.Delay(5);
    }
    test.ok(case.name, format_args!("a pick of two chained items ran both; the Title Bar? checkmark followed the T key on and off, through ResetMenuStrip; {bar}"));
    Ok(())
}

/// The screen that is left when a picture cannot be shown: its menus offer
/// what needs no picture, and the rest is ghosted and idle.
fn no_picture(test: &mut Test<'_>) -> Step {
    let sys = test.sys;
    let files = sys.asl.is_some();
    let checked = display::show(sys, None, false, |shown| -> Step<String> {
        ensure!(!shown.has_picture() && shown.pens.text.is_none() && shown.pens.readable, "the plain screen has a picture's pens");
        ensure!(matches!(shown.grab(), Err(display::Error::NoPicture)), "a screen without a picture can be grabbed");
        let mut ui = script();
        let context = &mut Context { ui: &mut ui, current: None };
        for command in Command::ALL {
            let wanted = match command {
                Command::Open => files,
                Command::About | Command::Quit => true,
                _ => false,
            };
            ensure!(enabled(shown, command)? == wanted, "{command:?} is {} without a picture", if wanted { "ghosted" } else { "not ghosted" });
        }
        for command in [Command::SaveAs, Command::Copy, Command::TopLeft, Command::Centre, Command::Information, Command::TitleBar] {
            ensure!(goes_on(pick(shown, context, command)), "{command:?} ends the show");
        }
        ensure!(goes_on(session::handle(shown, context, Event::TitleBar)) && goes_on(session::handle(shown, context, Event::Scroll(16, 16))), "a key does something without a picture");
        ensure!(told(context.ui).is_empty() && !shown.title_bar && shown.layout.origin == (0, 0), "a ghosted command did something");
        ensure!(goes_on(pick(shown, context, Command::About)) && told(context.ui).last().is_some_and(|text| text.contains("No picture")), "About... does not say there is no picture");
        ensure!(matches!(pick(shown, context, Command::Quit), Flow::Quit), "Quit does not quit");
        // This screen's title bar is always shown.
        Ok(format!("{}, {}x{}; {}; {}", shown.mode.name, shown.layout.screen.0, shown.layout.screen.1, menu_pens(shown)?, title_bar_pixels(shown)?))
    });
    let screen = checked.map_err(|error| format!("show: {error}"))??;
    sys.dos.Delay(10);
    test.ok("no picture", format_args!("plain screen ({screen}): Open...{}, About... and Quit offered, the other six items ghosted and idle", if files { "" } else { " (ghosted, no asl.library)" }));
    Ok(())
}

/// Screens opened and closed over and over, each with menus made anew,
/// attached, updated, taken off and attached again: no memory is lost.
fn rounds(test: &mut Test<'_>) -> Step {
    let sys = test.sys;
    let opened = made(ilbm::test_picture(400, 300, 3, Some(0)).map_err(|error| error.to_string())?, "rounds");
    let round = || -> Step {
        let done = display::show(sys, Some(&opened.picture), false, |shown| -> Step {
            let mut ui = script();
            let context = &mut Context { ui: &mut ui, current: Some(&opened) };
            for on in [true, false] {
                let scrolled = goes_on(pick(shown, context, Command::Centre)) && goes_on(session::handle(shown, context, Event::Scroll(16, -16))) && goes_on(pick(shown, context, Command::TopLeft));
                ensure!(scrolled && goes_on(session::handle(shown, context, Event::TitleBar)) && shown.title_bar == on && checked(shown)? == on, "a round went wrong");
            }
            Ok(())
        });
        done.map_err(|error| format!("show: {error}"))?
    };
    let free = || (sys.exec.AvailMem(t::MEMF_ANY), sys.exec.AvailMem(t::MEMF_CHIP));
    // The first round loads what the system keeps: fonts, the display's own structures.
    round()?;
    let before = free();
    const ROUNDS: usize = 6;
    for _ in 0..ROUNDS {
        ensure!(!sys.interrupted(), "interrupted");
        round()?;
    }
    let after = free();
    ensure!(after.0 >= before.0 && after.1 >= before.1, "{} bytes ({} of chip memory) lost over {ROUNDS} rounds", before.0.saturating_sub(after.0), before.1.saturating_sub(after.1));
    test.ok("rounds", format_args!("{ROUNDS} screens with menus made, attached, updated, reset and freed: {} bytes free before, {} after", before.0, after.0));
    Ok(())
}

/// One picture after another, as `Open...` brings them: each on a screen
/// of its own mode with menus made anew, the title bar's setting carried
/// along, and a picture that cannot be shown leaving a plain screen.
fn pictures(test: &mut Test<'_>, iffparse: &Iffparse) -> Step {
    let sys = test.sys;
    let sizes = [(SAVED, 320, 200, 4, Some(0)), (GRABBED, 400, 300, 2, Some(0)), (DAMAGED, 61, 33, 8, None)];
    for (name, width, height, planes, camg) in sizes {
        let picture = ilbm::test_picture(width, height, planes, camg).map_err(|error| error.to_string())?;
        iff::save(&sys, iffparse, name, &picture).map_err(|error| format!("save: {error}"))?;
    }
    let first = session::open(&sys, SAVED)?;
    // The files the user picks, last first.
    let mut ui = Ui::Script { files: vec![SAVED.to_owned(), DAMAGED.to_owned(), GRABBED.to_owned()], told: Vec::new() };
    let (mut screens, mut failure) = (Vec::new(), None);
    let ended = session::pictures(sys, first, &mut ui, |shown, context| {
        let step = screens.len();
        screens.push(if shown.has_picture() { format!("{}x{}", shown.layout.picture.0, shown.layout.picture.1) } else { "none".to_string() });
        one_screen(step, shown, context).unwrap_or_else(|why| {
            failure = Some(format!("screen {}: {why}", step + 1));
            Flow::Quit
        })
    });
    for (name, ..) in sizes {
        sys.dos.DeleteFile(name).map_err(|error| format!("delete: {error}"))?;
    }
    if let Some(why) = failure {
        return Err(why);
    }
    ensure!(ended == Ok(Ended::Quit) && screens.len() == 4, "the show ended with {ended:?} after {} screens", screens.len());
    test.ok("pictures", format_args!("Open... led through {} screens, each with its own menus; the title bar setting was carried along", screens.join(", ")));
    Ok(())
}

/// What the scripted user does on each screen of [`pictures`].
fn one_screen(step: usize, shown: &mut Shown<'_>, context: &mut Context<'_>) -> Step<Flow> {
    let (size, title_bar) = (shown.layout.picture, shown.title_bar);
    match step {
        0 => {
            ensure!(size == (320, 200) && !title_bar, "the first picture is not the one opened");
            ensure!(goes_on(session::handle(shown, context, Event::TitleBar)) && shown.title_bar, "the T key does not switch the title bar on");
        }
        1 => ensure!(size == (400, 300) && title_bar, "the second picture is not the one opened, or the title bar went off"),
        // Eight planes: a plain screen on the original and enhanced chip sets, the picture on AGA.
        2 if shown.has_picture() => ensure!(size == (61, 33) && title_bar, "the third picture is not the one opened"),
        2 => ensure!(told(context.ui).last().is_some_and(|text| text.contains("bitplanes")) && title_bar, "the plain screen does not say why: {:?}", told(context.ui).last()),
        3 => ensure!(size == (320, 200) && title_bar, "the first picture did not come back"),
        _ => return Err("more screens than pictures".to_string()),
    }
    // Menus made anew for this screen carry the state of the last.
    ensure!(checked(shown)? == (title_bar || step == 0) || !shown.has_picture(), "the new menus' checkmark is not the title bar's state");
    ensure!(enabled(shown, Command::SaveAs)? == shown.has_picture(), "Save As... does not follow the picture");
    match pick(shown, context, if step == 3 { Command::Quit } else { Command::Open }) {
        Flow::Continue => Err(format!("the pick did nothing: {:?}", told(context.ui).last())),
        flow => Ok(flow),
    }
}

fn write_file(sys: &Sys<'_>, name: &CStr, bytes: &[u8]) -> Step {
    let file = sys.dos.Open(name, OpenMode::New).map_err(|error| format!("cannot create {name:?}: {error}"))?;
    let written = sys.dos.Write(&file, bytes).map_err(|error| format!("cannot write {name:?}: {error}"))?;
    ensure!(written == bytes.len(), "{name:?} took {written} of {} bytes", bytes.len());
    sys.dos.Close(file).map_err(|error| format!("cannot close {name:?}: {error}"))
}

/// Files built byte by byte, independently of iffparse.library's writer:
/// sound ones that must load, and broken ones that must be refused with the
/// right reason.
fn damaged_files(test: &mut Test<'_>, iffparse: &Iffparse) -> Step {
    let sys = test.sys;
    let picture = ilbm::test_picture(53, 19, 3, None).map_err(|error| error.to_string())?;
    let header = picture.header.to_bytes();
    let cmap = ilbm::cmap_from_palette(&picture.palette);
    let body = picture.encode_body().map_err(|error| error.to_string())?;
    let load = |bytes: &[u8]| {
        write_file(&sys, DAMAGED, bytes)?;
        Ok::<_, String>(iff::load(&sys, iffparse, DAMAGED).map(|loaded| loaded.picture))
    };

    let whole = ilbm::form(ILBM, &[(BMHD, &header), (CMAP, &cmap), (BODY, &body)]);
    ensure!(load(&whole)?.as_ref() == Ok(&picture), "a hand-built ILBM does not load as the picture it holds");
    test.ok("hand-built file", format_args!("{} bytes load as the picture they hold", whole.len()));

    // Not compressed, with a mask plane after the planes of every row.
    let masked = Header { masking: Masking::HasMask, compressed: false, ..picture.header };
    let mut rows = Vec::new();
    for y in 0..picture.header.height as usize {
        for plane in 0..picture.header.planes as usize {
            rows.extend_from_slice(picture.row(y, plane));
        }
        rows.extend_from_slice(&vec![0xA5; picture.header.row_bytes()]);
    }
    let loaded = load(&ilbm::form(ILBM, &[(BMHD, &masked.to_bytes()), (CMAP, &cmap), (BODY, &rows)]))?.map_err(|error| format!("masked file: {error}"))?;
    ensure!(loaded.same_pixels(&picture) && loaded.header.masking == Masking::None, "a mask plane is not skipped");
    test.ok("masked file", "uncompressed body with a mask plane loads without the mask");

    let refused = |test: &mut Test<'_>, what: &str, bytes: &[u8], expected: &dyn Fn(&iff::Error) -> bool| {
        match load(bytes)? {
            Ok(_) => Err(format!("{what}: loaded as a picture")),
            Err(error) if expected(&error) => {
                test.ok(what, format_args!("refused: {error}"));
                Ok(())
            }
            Err(error) => Err(format!("{what}: refused for the wrong reason: {error} ({error:?})")),
        }
    };
    let picture_error = |wanted: ilbm::Error| move |error: &iff::Error| *error == iff::Error::Picture(wanted.clone());
    // Cut inside the BODY: iffparse reads what is there, and the rows run out.
    refused(test, "truncated file", &whole[..whole.len() - body.len() / 2], &|error| matches!(error, iff::Error::Picture(ilbm::Error::BodyTruncated { .. }) | iff::Error::Iff(_)))?;
    // Cut inside the colour map, before any BODY.
    refused(test, "file cut before its BODY", &whole[..12 + 8 + header.len() + 8 + 5], &|error| matches!(error, iff::Error::Iff(_) | iff::Error::Picture(ilbm::Error::NoBody)))?;
    let mut bad = header;
    bad[8] = 0;
    refused(test, "BMHD with no planes", &ilbm::form(ILBM, &[(BMHD, &bad), (BODY, &body)]), &picture_error(ilbm::Error::Planes(0)))?;
    bad[8] = 24;
    refused(test, "BMHD with 24 planes", &ilbm::form(ILBM, &[(BMHD, &bad), (BODY, &body)]), &picture_error(ilbm::Error::Planes(24)))?;
    bad = header;
    bad[10] = 7;
    refused(test, "BMHD with unknown compression", &ilbm::form(ILBM, &[(BMHD, &bad), (BODY, &body)]), &picture_error(ilbm::Error::Compression(7)))?;
    refused(test, "short BMHD", &ilbm::form(ILBM, &[(BMHD, &header[..10]), (BODY, &body)]), &picture_error(ilbm::Error::ShortHeader(10)))?;
    refused(test, "missing BMHD", &ilbm::form(ILBM, &[(CMAP, &cmap), (BODY, &body)]), &picture_error(ilbm::Error::NoHeader))?;
    refused(test, "missing BODY", &ilbm::form(ILBM, &[(BMHD, &header), (CMAP, &cmap)]), &picture_error(ilbm::Error::NoBody))?;
    refused(test, "IFF sound file", &ilbm::form(ilbm::id(b"8SVX"), &[(ilbm::id(b"VHDR"), &[0; 20]), (BODY, &[0; 64])]), &|error| *error == iff::Error::NotIlbm)?;
    let text = b"This is a text file, not a picture.\nIt has two lines.\n";
    refused(test, "text file", text, &|error| *error == iff::Error::NotIlbm)?;
    refused(test, "empty file", &[], &|error| matches!(error, iff::Error::NotIlbm | iff::Error::Iff(_)))?;

    // The fallback for what is not an ILBM must refuse what is not a picture.
    if sys.datatypes.is_some() {
        write_file(&sys, DAMAGED, text)?;
        match datatype::load(&sys, DAMAGED) {
            Err(error @ datatype::Error::NotPicture(_)) => test.ok("text file", format_args!("datatypes.library: {error}")),
            Err(error) => return Err(format!("text file through datatypes.library: wrong reason: {error}")),
            Ok(_) => return Err("text file through datatypes.library: loaded as a picture".to_string()),
        }
    } else {
        test.skip("text file", "no datatypes.library 39: fallback not tried");
    }
    sys.dos.DeleteFile(DAMAGED).map_err(|error| format!("delete: {error}"))?;
    match iff::load(&sys, iffparse, DAMAGED) {
        Err(error @ iff::Error::Dos(..)) => test.ok("missing file", format_args!("refused: {error}")),
        Err(error) => return Err(format!("missing file: wrong reason: {error}")),
        Ok(_) => return Err("missing file: loaded as a picture".to_string()),
    }
    Ok(())
}
