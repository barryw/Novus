//! `--selftest`: drives the real window without a user. Pages are chosen,
//! updates forced, the layout checked at the smallest size, the window
//! resized several times with the gadgets checked after each, a report
//! saved and read back, and Ctrl-C sent, through the same handlers and the
//! same `Wait` the user's actions reach; then everything is closed and free
//! memory compared.

use crate::app::{App, Flow, read_file};
use crate::fmt::latin1;
use crate::layout::{self, Command, Layout, Part};
use crate::model::Page;
use crate::sys::System;
use crate::ui::{Event, Pen, Shown, Ui, UiLibs};
use amiga_layout::Rect;
use amiga_sys::types as t;

const REPORT: &std::ffi::CStr = c"RAM:sysmon-selftest.txt";
/// Updates come this often during the test, in microseconds.
const INTERVAL: u32 = 100_000;
/// How many times to wait for an event that must come.
const PATIENCE: usize = 100;
/// How far free memory may differ after a second, identical run: other
/// tasks allocate too, but not much on an idle system.
const LEAK_BOUND: u32 = 16 * 1024;
/// The row the list is scrolled to before the window is resized.
const TOP: u32 = 5;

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

/// Checks the window as it is now: the layout has no fault in the inner
/// area, the gadgets are where the layout puts them, the cycle gadget
/// shows the page and the list holds the page's rows.
fn inspect(app: &App<'_>) -> Result<Shown, String> {
    let (ui, layout) = (&app.ui, app.ui.layout());
    if let Some(fault) = layout.fault(ui.metrics(), ui.inner()) {
        return Err(format!("the layout in {:?} is wrong: {fault}", ui.inner()));
    }
    let shown = ui.shown().ok_or("the window has no gadgets")?;
    let list = layout.rect(Part::List);
    check(shown.cycle == layout.rect(Part::Cycle), || format!("the cycle gadget is at {:?}, not {:?}", shown.cycle, layout.rect(Part::Cycle)))?;
    check(shown.update == layout.rect(Part::Update), || format!("the button is at {:?}, not {:?}", shown.update, layout.rect(Part::Update)))?;
    // GadTools keeps a list view's own box inside the one it was given: whole rows, beside the scroll bar.
    let inside = shown.list.x >= list.x && shown.list.y >= list.y && shown.list.right() <= list.right() && shown.list.bottom() <= list.bottom();
    check(inside && shown.list.w > 0 && shown.list.h > 0, || format!("the list view is at {:?}, not in {list:?}", shown.list))?;
    let page = Page::ALL.iter().position(|page| *page == app.page());
    check(shown.page.is_none() || shown.page == page, || format!("the cycle gadget shows page {:?}, not {page:?}", shown.page))?;
    check(shown.rows == app.rows().len(), || format!("the list holds {} rows of {}", shown.rows, app.rows().len()))?;
    let (header, status) = (app.shown_header(), app.status());
    check(header.chars().count() <= ui.columns() && app.header().starts_with(&header), || format!("the titles \"{header}\" do not fit {} characters", ui.columns()))?;
    check(status.chars().count() <= ui.status_columns(), || format!("the status line \"{status}\" does not fit {} characters", ui.status_columns()))?;
    Ok(shown)
}

/// Sizes the window to `to`, as the size gadget would, waits for the new
/// size and checks that everything followed.
fn resize(app: &mut App<'_>, libs: &UiLibs, to: (i16, i16)) -> Result<Shown, String> {
    let from = (app.ui.window().width(), app.ui.window().height());
    if from != to {
        libs.intuition.SizeWindow(app.ui.window(), to.0 - from.0, to.1 - from.1);
        wait_for(app, Event::Resized)?;
    }
    let now = (app.ui.window().width(), app.ui.window().height());
    check(now == to, || format!("the window is {now:?} after sizing it from {from:?} to {to:?}"))?;
    inspect(app)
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
    step!("window: {} by {} on a {} by {} screen; {}; cells {} by {}", size(&app).0, size(&app).1, screen.width(), screen.height(), app.ui.fonts(), metrics.cell.w, metrics.cell.h);

    // The layout in the smallest inner area, with and without the graph.
    let (inner, min) = (app.ui.inner(), metrics.min_inner());
    let smallest = Rect { w: min.w, h: min.h, ..inner };
    for graph in [false, true] {
        if let Some(fault) = Layout::new(&metrics, graph, smallest).fault(&metrics, smallest) {
            return Err(format!("the layout at its smallest size is wrong: {fault}"));
        }
    }
    let least = app.ui.min_size();
    check(least.w <= size(&app).0 && least.h <= size(&app).1, || format!("the window opened smaller than its minimum {least:?}"))?;
    step!(
        "layout: smallest inner area {} by {} (window {} by {}), {}; every part inside it, apart, and at least its measured size",
        min.w,
        min.h,
        least.w,
        least.h,
        if app.ui.shows_all_at_least() { "every page's text whole" } else { "the screen is too narrow for every page's text: first column and first status field" }
    );

    // Every page, through the cycle gadget's handler.
    for (index, &page) in Page::ALL.iter().enumerate() {
        check(app.handle(Event::Page(index)) == Flow::Continue, || format!("page {} ended the program", page.title()))?;
        let rows = app.rows();
        inspect(&app)?;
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
        let columns = |header: &str| header.split_whitespace().count();
        step!("page {}: {} rows, {} of {} columns in {} characters: \"{}\"", page.title(), rows.len(), columns(&app.shown_header()), columns(&app.header()), app.ui.columns(), app.shown_header());
    }

    step!("status: {} characters fit: \"{}\"", app.ui.status_columns(), app.status());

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

    // Resizing, as the size gadget does it: the list scrolled, then smaller, larger and
    // between, on a page without the graph and on the one with it.
    let (open, least) = (size(&app), (least.w, least.h));
    // Not a whole number of rows or characters from either.
    let between = ((open.0 + least.0) / 2 + 3, (open.1 + least.1) / 2 + 4);
    check(open != least, || "the window opened at its smallest size: nothing to resize".to_string())?;
    app.handle(Event::Page(Page::ALL.len() - 1));
    check(app.rows().len() > TOP as usize + 20, || "the hardware page is too short to scroll".to_string())?;
    app.ui.scroll_list(TOP);
    let mut before = inspect(&app)?;
    for (page, sizes) in [(Page::ALL.len() - 1, [least, open, between]), (1, [least, open, least])] {
        if app.page() != Page::ALL[page] {
            app.handle(Event::Page(page));
            before = inspect(&app)?;
        }
        for to in sizes {
            let had = app.ui.layout().clone();
            let after = resize(&mut app, &libs, to)?;
            let moved = [Part::Cycle, Part::Update, Part::List, Part::Status].into_iter().filter(|&part| had.get(part) != app.ui.layout().get(part)).count();
            check(moved > 0, || format!("nothing moved when the window became {to:?}"))?;
            check(after.page == before.page && after.rows == before.rows, || format!("the gadgets lost their state: {before:?} became {after:?}"))?;
            check(page == 1 || after.top.is_none() || after.top == Some(TOP), || format!("the list is at row {:?}, not {TOP}", after.top))?;
            check((page == 1) == app.plot_area().is_some(), || "the graph is on the wrong page".to_string())?;
            step!(
                "resize: page {} to {} by {}: button at {:?}, list view {:?} in {:?}; cycle gadget at page {}, list at row {} of {}",
                Page::ALL[page].title(),
                to.0,
                to.1,
                (after.update.x, after.update.y),
                (after.list.x, after.list.y, after.list.w, after.list.h),
                app.ui.layout().get(Part::List).map_or((0, 0, 0, 0), |list| (list.x, list.y, list.w, list.h)),
                after.page.map_or("? (not readable before V39)".to_string(), |page| page.to_string()),
                after.top.map_or("? (not readable before V39)".to_string(), |top| top.to_string()),
                after.rows
            );
            before = after;
        }
    }

    // Smaller than the smallest: Intuition must leave the window as it is.
    libs.intuition.SizeWindow(app.ui.window(), -8, -8);
    let mut resized = false;
    for _ in 0..3 {
        for _ in 0..PATIENCE {
            let events = app.ui.wait();
            for &event in &events {
                check(app.handle(event) == Flow::Continue, || format!("{event:?} ended the program"))?;
            }
            resized |= events.contains(&Event::Resized);
            if events.contains(&Event::Tick) {
                break;
            }
        }
    }
    check(size(&app) == least, || format!("the window is {:?}, smaller than its minimum {least:?}", size(&app)))?;
    inspect(&app)?;
    step!("limits: sizing the smallest window by (-8, -8) left it {} by {} after three ticks{}", least.0, least.1, if resized { "; a size event came all the same" } else { "; no size event came" });
    resize(&mut app, &libs, open)?;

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
    // One character a byte: the file is ISO 8859-1, the text here UTF-8.
    check(text.chars().count() == written, || format!("{written} bytes written, {} read back", text.chars().count()))?;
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
