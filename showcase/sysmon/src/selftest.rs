//! `--selftest`: drives the real window without a user. Pages are chosen,
//! updates forced, the window resized, a report saved and read back, and
//! Ctrl-C sent, through the same handlers and the same `Wait` the user's
//! actions reach; then everything is closed and free memory compared.

use crate::app::{App, Flow, read_file};
use crate::fmt::latin1;
use crate::layout::{self, Command};
use crate::model::Page;
use crate::sys::System;
use crate::ui::{Event, Pen, Ui, UiLibs};
use amiga_sys::types as t;

const REPORT: &std::ffi::CStr = c"RAM:sysmon-selftest.txt";
/// Updates come this often during the test, in microseconds.
const INTERVAL: u32 = 100_000;
/// How many times to wait for an event that must come.
const PATIENCE: usize = 100;
/// How far free memory may differ after a second, identical run: other
/// tasks allocate too, but not much on an idle system.
const LEAK_BOUND: u32 = 16 * 1024;

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition { Ok(()) } else { Err(what()) }
}

pub fn run(system: &System) -> Result<(), String> {
    let mut name = [0u8; 108];
    let program = system.dos.GetProgramName(&mut name).map_err(|error| format!("no program name: {error}"))?;
    let program = latin1(system.dos.FilePart(program).to_bytes());
    println!("selftest: program {program}, numbers {}", if system.localized() { "grouped by locale.library" } else { "plain" });

    let free = || system.exec.AvailMem(t::MEMF_ANY);
    let start = free();
    cycle(system, &program, true)?;
    // The first run loads libraries from disk and opens the Workbench screen, which stay.
    let first = free();
    cycle(system, &program, false)?;
    let second = free();
    println!("memory: {start} bytes free at the start, {first} after one run, {second} after a second run");
    check(first.abs_diff(second) <= LEAK_BOUND, || format!("{} bytes are missing after the second run", first.abs_diff(second)))
}

/// Waits for events until `wanted` arrives, handling all of them.
fn wait_for(app: &mut App<'_>, wanted: Event) -> Result<(), String> {
    for _ in 0..PATIENCE {
        let events = app.ui.wait();
        for &event in &events {
            check(app.handle(event) == Flow::Continue, || format!("{event:?} ended the program"))?;
        }
        if events.contains(&wanted) {
            return Ok(());
        }
    }
    Err(format!("{wanted:?} did not arrive"))
}

fn cycle(system: &System, program: &str, say: bool) -> Result<(), String> {
    macro_rules! step {
        ($($text:tt)*) => { if say { println!($($text)*) } };
    }
    let libs = UiLibs::open().map_err(|error| error.to_string())?;
    let screen = libs.intuition.LockPubScreen(None).ok_or("there is no public screen")?;
    let ui = Ui::open(system, &libs, &screen)?;
    let mut app = App::new(system, ui, libs.has_requester());
    let size = |app: &App<'_>| (app.ui.window().width(), app.ui.window().height());
    let metrics = *app.ui.metrics();
    step!("window: {} by {} on a {} by {} screen; {}; cells {} by {}", size(&app).0, size(&app).1, screen.width(), screen.height(), app.ui.fonts(), metrics.cell_w, metrics.cell_h);

    // Every page, through the cycle gadget's handler.
    for (index, &page) in Page::ALL.iter().enumerate() {
        check(app.handle(Event::Page(index)) == Flow::Continue, || format!("page {} ended the program", page.title()))?;
        let rows = app.rows();
        let has = |needle: &str| rows.iter().any(|row| row.contains(needle));
        check(app.page() == page && !rows.is_empty() && !app.header().is_empty(), || format!("page {} is empty", page.title()))?;
        let found = match page {
            Page::Tasks => rows.iter().any(|row| row.contains(program) && row.contains("  run  ")),
            Page::Memory => has("chip") && app.plot_area().is_some(),
            Page::Libraries => has("exec.library") && has("dos.library") && has("graphics.library"),
            Page::Devices => has("timer.device"),
            Page::Volumes => has("RAM:"),
            Page::Hardware => has("CPU") && has("680") && has("E clock"),
            Page::Resources | Page::Ports | Page::Semaphores => true,
        };
        check(found, || format!("page {} lacks what must be on it:\n{}", page.title(), rows.join("\n")))?;
        step!("page {}: {} rows under \"{}\"", page.title(), rows.len(), app.header());
    }

    // The graph: forced updates, then its newest column must hold both curves.
    app.handle(Event::Page(1));
    for _ in 0..6 {
        app.handle(Event::Tick);
    }
    let plot = app.plot_area().ok_or("the memory page has no graph")?;
    let curve = [app.ui.pen_number(Pen::Shine), app.ui.pen_number(Pen::Fill)];
    // The newest column was drawn; the three before it were drawn, then scrolled left.
    let drawn = |column: i16| {
        let x = plot.right() - column * crate::graph::STEP;
        (plot.y..=plot.bottom()).filter(|&y| app.ui.pixel(x, y).is_some_and(|pen| curve.contains(&pen))).count()
    };
    let columns: Vec<usize> = (0..4).map(drawn).collect();
    check(app.samples() >= 7 && columns.iter().all(|&pixels| pixels >= 1), || format!("the graph is not drawn: {} samples, curve pixels {columns:?}", app.samples()))?;
    step!("graph: {} samples; curve pixels in the newest four columns of a {} by {} plot: {columns:?}", app.samples(), plot.w, plot.h);

    // The timer, through the same Wait as the window's port.
    app.override_interval(INTERVAL);
    let before = app.samples();
    wait_for(&mut app, Event::Tick)?;
    wait_for(&mut app, Event::Tick)?;
    check(app.samples() >= before + 2, || "ticks did not update the page".to_string())?;
    step!("timer: two ticks of {} ms arrived and updated the page", INTERVAL / 1000);

    // A resize, as the size gadget makes it.
    let (slack_w, slack_h) = app.ui.slack();
    let (dx, dy) = (-slack_w.min(5 * metrics.cell_w), -slack_h.min(2 * metrics.cell_h));
    check(dx != 0 || dy != 0, || "the window is already as small as it gets: nothing to resize".to_string())?;
    let (old_size, old_list) = (size(&app), app.ui.layout().list);
    libs.intuition.SizeWindow(app.ui.window(), dx, dy);
    wait_for(&mut app, Event::Resized)?;
    let new_list = app.ui.layout().list;
    check(size(&app) == (old_size.0 + dx, old_size.1 + dy), || format!("the window is {:?} after resizing {old_size:?} by ({dx}, {dy})", size(&app)))?;
    check(new_list != old_list && !app.rows().is_empty() && app.plot_area().is_some(), || "the window was not laid out again".to_string())?;
    step!("resize: by ({dx}, {dy}) to {} by {}; list {} by {} -> {} by {}", size(&app).0, size(&app).1, old_list.w, old_list.h, new_list.w, new_list.h);

    // The menus: each rate by its menu number.
    for rate in [1, 5, 0, 2] {
        let code = layout::menu_code(Command::Rate(rate)).ok_or("a rate has no menu item")?;
        let command = layout::command(code).ok_or("a menu number has no command")?;
        app.handle(Event::Command(command));
        check(app.rate() == rate, || format!("the rate is {} after choosing {rate}", app.rate()))?;
    }
    step!("menus: update rates 1, 5, paused and 2 chosen by menu number");

    // The report, written and read back through dos.library.
    let written = app.save(REPORT)?;
    let text = read_file(system, REPORT)?;
    let deleted = system.dos.DeleteFile(REPORT);
    check(text.len() == written, || format!("{written} bytes written, {} read back", text.len()))?;
    for page in Page::ALL {
        check(text.contains(&format!("== {} ==", page.title())), || format!("the report lacks the page {}", page.title()))?;
    }
    for needle in ["exec.library", "dos.library", "timer.device", "RAM:", "CPU", program] {
        check(text.contains(needle), || format!("the report lacks {needle}"))?;
    }
    deleted.map_err(|error| format!("cannot delete the report: {error}"))?;
    step!("report: {written} bytes in {} lines, with every page, exec.library, dos.library, {program} and RAM:", text.lines().count());
    step!("requester: asl.library {}", if libs.requester_ready() { "allocates a file requester" } else { "is not available; Save uses RAM:sysmon.txt" });

    // Ctrl-C, through Wait.
    system.exec.SetSignal(t::SIGBREAKF_CTRL_C, t::SIGBREAKF_CTRL_C);
    let events = app.ui.wait();
    check(events.contains(&Event::Break) && app.handle(Event::Break) == Flow::Quit, || format!("Ctrl-C gave {events:?}"))?;
    step!("break: Ctrl-C arrived through Wait and quits");
    Ok(())
}
