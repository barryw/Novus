//! `--selftest`: drives the real window without a user. Pages are chosen,
//! updates forced, the layout checked at the smallest size, the
//! gadgets clicked with real input events (`input.device`), the window
//! resized several times with the gadgets checked after each, every menu
//! item found, picked, checked and ghosted as the state changes, a report
//! saved and read back, and Ctrl-C sent, through the same handlers and the
//! same `Wait` the user's actions reach; then everything is closed and free
//! memory compared.

use crate::app::{App, Flow, read_file};
use crate::fmt::latin1;
use crate::layout::{self, Command, DEFAULT_RATE, Layout, Part};
use crate::model::Page;
use crate::sys::System;
use crate::ui::{Event, Hand, Pen, Shown, UiLibs, menu_number};
use amiga::layout::Rect;
use amiga_sys::intuition::FULLMENUNUM;
use amiga_sys::types as t;

const REPORT: &std::ffi::CStr = c"RAM:sysmon-selftest.txt";
/// Updates come this often during the test, in microseconds.
const INTERVAL: u32 = 100_000;
/// How many times to wait for an event that must come.
const PATIENCE: usize = 100;
/// How far free memory may differ after another, identical run: other
/// tasks allocate too, but not much on an idle system.
const LEAK_BOUND: u32 = 16 * 1024;
/// The row the list is scrolled to before the window is resized.
const TOP: u16 = 5;
/// The rates the Settings menu offers.
const RATES: [u8; 4] = [1, 2, 5, 0];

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
    let mut after = vec![free()];
    for _ in 0..3 {
        cycle(system, &program, false)?;
        after.push(free());
    }
    println!("memory: {start} bytes free at the start; after each of four runs, menus and gadgets made and freed in each: {after:?}");
    let worst = after.windows(2).map(|pair| pair[0].abs_diff(pair[1])).max().unwrap_or(0);
    check(worst <= LEAK_BOUND, || format!("{worst} bytes are missing after a run"))
}

/// Checks the window as it is now: the layout has no fault in the inner
/// area, the gadgets are where the layout puts them, the cycle gadget
/// shows the page and the list holds the page's rows.
fn inspect(app: &App<'_>) -> Result<Shown, String> {
    let stage = &app.stage;
    let layout = stage.layout();
    if let Some(fault) = layout.fault(stage.metrics(), stage.inner()) {
        return Err(format!("the layout in {:?} is wrong: {fault}", stage.inner()));
    }
    let shown = stage.shown();
    let list = layout.rect(Part::List);
    check(shown.cycle == layout.rect(Part::Cycle), || format!("the cycle gadget is at {:?}, not {:?}", shown.cycle, layout.rect(Part::Cycle)))?;
    check(shown.update == layout.rect(Part::Update), || format!("the button is at {:?}, not {:?}", shown.update, layout.rect(Part::Update)))?;
    check(shown.list == list, || format!("the list view is at {:?}, not {list:?}", shown.list))?;
    let page = app.page_index();
    check(shown.page.is_none() || shown.page == Some(page), || format!("the cycle gadget shows page {:?}, not {page}", shown.page))?;
    check(shown.rows == app.rows().len(), || format!("the list holds {} rows of {}", shown.rows, app.rows().len()))?;
    let (header, status) = (app.shown_header(), app.status());
    check(header.chars().count() <= stage.columns() && app.header().starts_with(&header), || format!("the titles \"{header}\" do not fit {} characters", stage.columns()))?;
    check(status.chars().count() <= stage.status_columns(), || format!("the status line \"{status}\" does not fit {} characters", stage.status_columns()))?;
    Ok(shown)
}

/// Checks the menu strip as it is now: every item of the menus is found by
/// its menu number (`FULLMENUNUM` of where it is) and is the item it should
/// be, the page shown and the rate in use are the only ones checked, and an
/// item is ghosted exactly when it cannot be used. Returns how many items.
fn inspect_menus(app: &App<'_>) -> Result<usize, String> {
    let (stage, state) = (&app.stage, app.menu_state());
    let mut items = 0;
    for spec in layout::specs() {
        let Some((menu, item, sub)) = spec.place else { continue };
        let number = FULLMENUNUM(menu, item, sub);
        let found = stage.item(number).ok_or_else(|| format!("no item has menu number {number:#06x} ({:?})", spec.entry))?;
        check(found.user_data() == spec.id, || format!("menu number {number:#06x} finds item {}, not {} ({:?})", found.user_data(), spec.id, spec.entry))?;
        items += 1;
        let Some(command) = spec.entry.command() else { continue };
        check(menu_number(command) == Some(number), || format!("{command:?} is not at {number:#06x}"))?;
        let flags = found.flags();
        let (checked, enabled) = (flags & t::CHECKED as u16 != 0, flags & t::ITEMENABLED as u16 != 0);
        check(state.checked(command).unwrap_or(false) == checked, || format!("{command:?} is {}checked on page {:?} at rate {}", if checked { "" } else { "not " }, app.page(), app.rate()))?;
        check(layout::checks(command) == (flags & t::CHECKIT as u16 != 0), || format!("{command:?} has the wrong kind of item: flags {flags:#06x}"))?;
        check(state.enabled(command) == enabled, || format!("{command:?} is {} on page {:?}", if enabled { "enabled" } else { "ghosted" }, app.page()))?;
    }
    // What the strip does not have is not found: a fourth menu, a thirteenth item, a fifth rate.
    for missing in [FULLMENUNUM(3, 0, layout::NO_SUB), FULLMENUNUM(1, 12, layout::NO_SUB), FULLMENUNUM(2, 0, 4), t::MENUNULL as u16] {
        check(stage.item(missing).is_none(), || format!("menu number {missing:#06x} finds an item"))?;
    }
    Ok(items)
}

/// Handles an event, as `app::run` does, that must not end the program.
fn go(app: &mut App<'_>, event: Event) -> Result<(), String> {
    check(app.handle(event)? == Flow::Continue, || format!("{event:?} ended the program"))
}

/// Waits once, as `app::run` does, and handles what came; gives it.
fn pump(app: &mut App<'_>) -> Result<Vec<Event>, String> {
    let events = app.stage.wait();
    for &event in &events {
        go(app, event)?;
    }
    Ok(events)
}

/// Waits for events until this one arrives, handling all of them.
fn wait_for(app: &mut App<'_>, wanted: Event) -> Result<(), String> {
    for _ in 0..PATIENCE {
        if pump(app)?.contains(&wanted) {
            return Ok(());
        }
    }
    Err(format!("{wanted:?} did not arrive"))
}

fn size(app: &App<'_>) -> (i16, i16) {
    (app.stage.window().width(), app.stage.window().height())
}

/// Sizes the window, as the size gadget would, waits for the new size and
/// checks that everything followed; gives what the gadgets show.
fn resize(app: &mut App<'_>, libs: &UiLibs, to: (i16, i16)) -> Result<Shown, String> {
    let from = size(app);
    if from != to {
        libs.intuition.SizeWindow(app.stage.window(), to.0 - from.0, to.1 - from.1);
        wait_for(app, Event::Resized)?;
    }
    let now = size(app);
    check(now == to, || format!("the window is {now:?} after sizing it from {from:?} to {to:?}"))?;
    inspect_menus(app)?;
    inspect(app)
}

/// Picks menu items in one go, as an `IDCMP_MENUPICK` whose items are
/// chained by `NextSelect` reports them, through the handler such a message
/// reaches. Gives true if a pick asked to quit.
fn pick<const N: usize>(app: &mut App<'_>, commands: [Command; N]) -> Result<bool, String> {
    let numbers: Vec<u16> = commands.iter().filter_map(|&command| menu_number(command)).collect();
    check(numbers.len() == commands.len(), || format!("one of {commands:?} has no menu item"))?;
    let first = app.stage.link_picks(&numbers).ok_or_else(|| format!("one of {commands:?} is not in the strip"))?;
    let mut events = Vec::new();
    app.stage.picks(first, &mut events);
    check(events == commands.map(Event::Command), || format!("picking {commands:?} gave {events:?}"))?;
    let mut quit = false;
    for event in events {
        quit |= app.handle(event)? == Flow::Quit;
    }
    Ok(quit)
}

fn cycle(system: &System, program: &str, say: bool) -> Result<(), String> {
    macro_rules! step {
        ($($text:tt)*) => { if say { println!($($text)*) } };
    }
    let libs = UiLibs::open().map_err(|error| error.to_string())?;
    let screen = libs.intuition.LockPubScreen(None).ok_or("there is no public screen")?;
    // The window with its menus and gadgets, made as `app::run` makes them.
    let visual = libs.visual(&screen)?;
    let app = &mut App::open(system, &libs, &screen, &visual)?;

    let metrics = *app.stage.metrics();
    step!("window: {} by {} on a {} by {} screen; {}; cells {} by {}", size(app).0, size(app).1, screen.width(), screen.height(), app.stage.fonts(), metrics.cell.w, metrics.cell.h);

    // The layout in the smallest inner area, with and without the graph.
    let (inner, min) = (app.stage.inner(), metrics.min_inner());
    let smallest = Rect { w: min.w, h: min.h, ..inner };
    for graph in [false, true] {
        if let Some(fault) = Layout::new(&metrics, graph, smallest).fault(&metrics, smallest) {
            return Err(format!("the layout at its smallest size is wrong: {fault}"));
        }
    }
    let least = app.stage.min_size();
    check(least.w <= size(app).0 && least.h <= size(app).1, || format!("the window opened smaller than its minimum {least:?}"))?;
    step!(
        "layout: smallest inner area {} by {} (window {} by {}), {}; every part inside it, apart, and at least its measured size",
        min.w,
        min.h,
        least.w,
        least.h,
        if app.stage.shows_all_at_least() { "every page's text whole" } else { "the screen is too narrow for every page's text: first column and first status field" }
    );

    // The strip as the window opened: every item where its menu number says.
    let items = inspect_menus(app)?;
    check(app.page() == Page::Tasks && app.rate() == DEFAULT_RATE, || "the program did not start on its first page at its default rate".to_string())?;
    step!(
        "menus: {items} items and bars in {} menus, each found through ItemAddress by FULLMENUNUM of its place; Tasks and the {DEFAULT_RATE} s rate checked; Save As {}, Clear Graph ghosted",
        layout::specs().filter(|spec| spec.place.is_none()).count(),
        if libs.has_requester() { "enabled" } else { "ghosted (no asl.library)" }
    );

    // Every page, through the cycle gadget's handler; the menu's checkmark follows.
    for (index, &page) in Page::ALL.iter().enumerate() {
        go(app, Event::Page(index))?;
        let rows = app.rows();
        inspect(app)?;
        inspect_menus(app)?;
        let has = |needle: &str| rows.iter().any(|row| row.contains(needle));
        check(app.page() == page && !rows.is_empty() && !app.header().is_empty(), || format!("page {} is empty", page.title()))?;
        let found = match page {
            Page::Tasks => rows.iter().any(|row| row.contains(program) && row.contains("  run  ")),
            Page::Memory => has("chip") && app.stage.layout().get(Part::Plot).is_some(),
            Page::Libraries => has("exec.library") && has("dos.library") && has("graphics.library"),
            Page::Devices => has("timer.device"),
            Page::Volumes => has("RAM:"),
            Page::Hardware => has("CPU") && has("680") && has("E clock"),
            Page::Resources | Page::Ports | Page::Semaphores => true,
        };
        check(found, || format!("page {} lacks what must be on it:\n{}", page.title(), rows.join("\n")))?;
        let columns = |header: &str| header.split_whitespace().count();
        let header = app.shown_header();
        step!("page {}: {} rows, {} of {} columns in {} characters: \"{}\"", page.title(), rows.len(), columns(&header), columns(&app.header()), app.stage.columns(), header);
    }
    step!("menus: the checkmark followed the cycle gadget through all {} pages; Clear Graph was enabled on Memory alone", Page::ALL.len());

    step!("status: {} characters fit: \"{}\"", app.stage.status_columns(), app.status());

    // The graph: forced updates, then its newest column must hold both curves.
    go(app, Event::Page(1))?;
    for _ in 0..6 {
        go(app, Event::Tick)?;
    }
    let plot = app.stage.layout().get(Part::Plot).ok_or("the memory page has no graph")?;
    let curve = [app.stage.pen_number(Pen::Shine), app.stage.pen_number(Pen::Fill)];
    // The newest column was drawn; the three before it were drawn, then scrolled left.
    let drawn = |column: i16| {
        let x = plot.right() - column * crate::graph::STEP;
        (plot.y..=plot.bottom()).filter(|&y| app.stage.pixel(x, y).is_some_and(|pen| curve.contains(&pen))).count()
    };
    let columns: Vec<usize> = (0..4).map(drawn).collect();
    check(app.samples() >= 7 && columns.iter().all(|&pixels| pixels >= 1), || format!("the graph is not drawn: {} samples, curve pixels {columns:?}", app.samples()))?;
    step!("graph: {} samples; curve pixels in the newest four columns of a {} by {} plot: {columns:?}", app.samples(), plot.w, plot.h);

    // The timer, through the same Wait as the window's port.
    app.override_interval(INTERVAL);
    let before = app.samples();
    wait_for(app, Event::Tick)?;
    wait_for(app, Event::Tick)?;
    check(app.samples() >= before + 2, || "ticks did not update the page".to_string())?;
    step!("timer: two ticks of {} ms arrived and updated the page", INTERVAL / 1000);

    // Real clicks: written into the input stream, so that Intuition works the gadgets and
    // the messages come through the window's port, as from a user's mouse. The cycle gadget
    // leaves the page with the graph, so its gadgets are made anew while its own message
    // is handled; the button and a second click on the cycle gadget must still arrive.
    let hand = Hand::open(&system.exec).ok_or("cannot open input.device")?;
    libs.intuition.WindowToFront(app.stage.window());
    check(app.page() == Page::Memory, || format!("the page before the clicks is {:?}", app.page()))?;
    for (target, wanted) in [(Part::Cycle, Event::Page(2)), (Part::Update, Event::Update), (Part::Cycle, Event::Page(3))] {
        let area = app.stage.layout().rect(target);
        check(app.stage.click(&hand, area), || format!("the pointer did not reach {target:?} at {area:?}"))?;
        wait_for(app, wanted).map_err(|error| format!("after a click on {target:?}: {error}"))?;
        if let Event::Page(index) = wanted {
            check(app.page() == Page::ALL[index], || format!("the page is {:?} after the click for page {index}", app.page()))?;
        }
        inspect(app)?;
        inspect_menus(app)?;
    }
    drop(hand);
    step!("clicks: real left clicks through input.device on the cycle gadget (Memory to Libraries, gadgets made anew), the Update button and the cycle gadget again (Devices): each arrived as IDCMP_GADGETUP");

    // Resizing, as the size gadget does it: the list scrolled, then smaller, larger and
    // between, on a page without the graph and on the one with it. The menus are looked
    // at after each: they stay the window's while its gadgets are made anew.
    let (open, least) = (size(app), (least.w, least.h));
    // Not a whole number of rows or characters from either.
    let between = ((open.0 + least.0) / 2 + 3, (open.1 + least.1) / 2 + 4);
    check(open != least, || "the window opened at its smallest size: nothing to resize".to_string())?;
    go(app, Event::Page(Page::ALL.len() - 1))?;
    check(app.rows().len() > TOP as usize + 20, || "the hardware page is too short to scroll".to_string())?;
    app.stage.scroll_list(TOP);
    let mut before = inspect(app)?;
    for (page, sizes) in [(Page::ALL.len() - 1, [least, open, between]), (1, [least, open, least])] {
        if app.page() != Page::ALL[page] {
            go(app, Event::Page(page))?;
            before = inspect(app)?;
        }
        for to in sizes {
            let had = app.stage.layout().clone();
            let after = resize(app, &libs, to)?;
            let moved = [Part::Cycle, Part::Update, Part::List, Part::Status].into_iter().filter(|&part| had.get(part) != app.stage.layout().get(part)).count();
            check(moved > 0, || format!("nothing moved when the window became {to:?}"))?;
            check(after.page == before.page && after.rows == before.rows, || format!("the gadgets lost their state: {before:?} became {after:?}"))?;
            check(page == 1 || after.top.is_none() || after.top == Some(TOP.into()), || format!("the list is at row {:?}, not {TOP}", after.top))?;
            check((page == 1) == app.stage.layout().get(Part::Plot).is_some(), || "the graph is on the wrong page".to_string())?;
            step!(
                "resize: page {} to {} by {}: button at {:?}, list view {:?} in {:?}; cycle gadget at page {}, list at row {} of {}; menus intact",
                Page::ALL[page].title(),
                to.0,
                to.1,
                (after.update.x, after.update.y),
                (after.list.x, after.list.y, after.list.w, after.list.h),
                app.stage.layout().get(Part::List).map_or((0, 0, 0, 0), |list| (list.x, list.y, list.w, list.h)),
                after.page.map_or("? (not readable before V39)".to_string(), |page| page.to_string()),
                after.top.map_or("? (not readable before V39)".to_string(), |top| top.to_string()),
                after.rows
            );
            before = after;
        }
    }

    // Smaller than the smallest: Intuition must leave the window as it is.
    libs.intuition.SizeWindow(app.stage.window(), -8, -8);
    let mut resized = false;
    for _ in 0..3 {
        for _ in 0..PATIENCE {
            let events = pump(app)?;
            resized |= events.contains(&Event::Resized);
            if events.contains(&Event::Tick) {
                break;
            }
        }
    }
    check(size(app) == least, || format!("the window is {:?}, smaller than its minimum {least:?}", size(app)))?;
    inspect(app)?;
    step!("limits: sizing the smallest window by (-8, -8) left it {} by {} after three ticks{}", least.0, least.1, if resized { "; a size event came all the same" } else { "; no size event came" });
    resize(app, &libs, open)?;

    // The menus, each command through the handler of a menu pick. The pages: the cycle
    // gadget follows the menu (it can be asked from V39 on), and the checkmark, which a
    // pick made here and not by Intuition leaves where it was, is moved by the program.
    let mut readable = false;
    for index in (0..Page::ALL.len()).rev() {
        check(!pick(app, [Command::Page(index as u8)])?, || "a page ended the program".to_string())?;
        let shown = inspect(app)?;
        check(app.page() == Page::ALL[index], || format!("the page is {:?} after picking page {index}", app.page()))?;
        readable |= shown.page.is_some();
        inspect_menus(app)?;
    }
    step!("menus: all {} pages picked in View; the cycle gadget {} and the checkmark moved with each", Page::ALL.len(), if readable { "showed each" } else { "cannot be asked before V39" });
    for rate in [1, 5, 0, DEFAULT_RATE] {
        check(RATES.contains(&rate) && !pick(app, [Command::Rate(rate)])?, || "a rate ended the program".to_string())?;
        check(app.rate() == rate, || format!("the rate is {} after choosing {rate}", app.rate()))?;
        inspect_menus(app)?;
    }
    step!("menus: update rates 1, 5, paused and {DEFAULT_RATE} picked in Settings; one checkmark each time");

    // Two items in one go: both are done.
    check(!pick(app, [Command::Rate(5), Command::Page(1)])?, || "a chained pick ended the program".to_string())?;
    check(app.rate() == 5 && app.page() == Page::Memory, || format!("a chained pick of rate 5 and Memory left rate {} and page {:?}", app.rate(), app.page()))?;
    inspect(app)?;
    inspect_menus(app)?;
    step!("menus: rate 5 and Memory picked in one go: both done, both checked");

    // Update Now and Clear Graph, which is enabled on this page alone.
    let samples = app.samples();
    check(!pick(app, [Command::UpdateNow])? && app.samples() == samples + 1, || "Update Now did not sample".to_string())?;
    check(!pick(app, [Command::ClearGraph])? && app.samples() == 1, || format!("Clear Graph left {} samples", app.samples()))?;
    check(!pick(app, [Command::Page(0), Command::UpdateNow, Command::Rate(DEFAULT_RATE)])?, || "a chained pick ended the program".to_string())?;
    inspect_menus(app)?;
    // Ghosted now: Intuition would not report it, and the handler does nothing.
    let samples = app.samples();
    check(!pick(app, [Command::ClearGraph])? && app.samples() == samples, || "Clear Graph cleared a graph that is not shown".to_string())?;
    step!("menus: Update Now sampled; Clear Graph left one sample on Memory, and is ghosted and does nothing on Tasks");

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
    // Save, through the menu: the file it names, written and deleted again.
    let name = app.save_name().to_owned();
    check(!pick(app, [Command::Save])?, || "Save ended the program".to_string())?;
    let saved = read_file(system, &name)?;
    system.dos.DeleteFile(&name).map_err(|error| format!("cannot delete {}: {error}", latin1(name.to_bytes())))?;
    check(saved.contains("== Hardware ==") && app.status().starts_with("Saved "), || format!("Save wrote {} characters and said \"{}\"", saved.chars().count(), app.status()))?;
    if libs.has_requester() {
        step!("menus: Save wrote {} bytes to {}; Save As... and About... open requesters that wait for a user: not picked", saved.chars().count(), latin1(name.to_bytes()));
    } else {
        // Ghosted: the handler asks for no name and saves nothing.
        check(!pick(app, [Command::SaveAs])? && system.dos.DeleteFile(&name).is_err(), || "Save As saved without a requester".to_string())?;
        step!("menus: Save wrote {} bytes to {}; Save As... is ghosted and does nothing; About... opens a requester that waits for a user: not picked", saved.chars().count(), latin1(name.to_bytes()));
    }
    step!("requester: asl.library {}", if libs.requester_ready() { "allocates a file requester" } else { "is not available; Save As is ghosted" });

    // Quit, through the menu, and Ctrl-C, through Wait.
    check(pick(app, [Command::Quit])?, || "Quit did not quit".to_string())?;
    inspect_menus(app)?;
    system.exec.SetSignal(t::SIGBREAKF_CTRL_C, t::SIGBREAKF_CTRL_C);
    let events = app.stage.wait();
    check(events.contains(&Event::Break) && app.handle(Event::Break)? == Flow::Quit, || format!("Ctrl-C gave {events:?}"))?;
    step!("quit: Quit Sysmon... quits; Ctrl-C arrived through Wait and quits");
    Ok(())
}
