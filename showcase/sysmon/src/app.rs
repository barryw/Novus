//! The monitor itself: which page is shown, when it is read again, what
//! the window's own drawing looks like, what the menus must show, and the
//! text report. No `unsafe`: the system is read through `sys` and the window
//! driven through `ui`.

use crate::fmt::{Table, duration, join_within, latin1, to_latin1};
use crate::graph::{self, History, Sample};
use crate::layout::{Command, DEFAULT_RATE, MenuState, Part};
use crate::model::{self, MemTotals, Page};
use crate::sys::System;
use crate::ui::{Event, Gadgets, LEGENDS, Pen, Stage, UiLibs};
use amiga_sys::dos::OpenMode;
use amiga_sys::intuition::Screen;
use amiga_sys::types as t;
use std::ffi::{CStr, CString};

/// Samples kept for the graph: more than the widest window shows.
const HISTORY: usize = 1024;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Flow {
    Continue,
    Quit,
}

/// Every page as text, with the date and the time since power on.
pub fn report(system: &System) -> String {
    let clock = system.clock();
    let heading = [
        "sysmon snapshot".to_string(),
        format!("Taken {}, {} after power on", system.date(&system.dos.DateStamp(), true), duration(clock.uptime)),
    ];
    let pages: Vec<_> = Page::ALL.iter().map(|&page| (page, system.gather(page).table(&system.grouping))).collect();
    model::report(&heading, &pages)
}

/// Writes `text` to a new file through `dos.library`. The error names the file.
pub fn write_file(system: &System, path: &CStr, text: &str) -> Result<usize, String> {
    let dos = &system.dos;
    let failed = |error| format!("cannot write {}: {error}", latin1(path.to_bytes()));
    let bytes = to_latin1(text);
    let file = dos.Open(path, OpenMode::New).map_err(failed)?;
    let mut rest = bytes.as_slice();
    while !rest.is_empty() {
        let written = dos.Write(&file, rest).map_err(failed)?;
        if written == 0 {
            return Err(format!("cannot write {}: nothing was written", latin1(path.to_bytes())));
        }
        rest = &rest[written.min(rest.len())..];
    }
    // Close reports what a handler could not write from its buffers.
    dos.Close(file).map_err(failed)?;
    Ok(bytes.len())
}

pub fn read_file(system: &System, path: &CStr) -> Result<String, String> {
    let dos = &system.dos;
    let failed = |error| format!("cannot read {}: {error}", latin1(path.to_bytes()));
    let file = dos.Open(path, OpenMode::Old).map_err(failed)?;
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        match dos.Read(&file, &mut buffer).map_err(failed)? {
            // Every byte is a character of ISO 8859-1; line ends are kept.
            0 => return Ok(bytes.iter().map(|&byte| byte as char).collect()),
            read => bytes.extend_from_slice(&buffer[..read]),
        }
    }
}

/// Where Save writes until Save As has chosen another file.
const SAVE_NAME: &CStr = c"RAM:sysmon.txt";

/// Handles one event, then brings the gadgets and the menus in step with
/// what it changed, and gives the `Flow`. A `Gadgets` and a `Bar` borrow the
/// gadget list and the menus they attach, so only the function that owns all
/// four can take one out of the window, change what it borrowed and put it
/// back: this is a macro for that function, which must return a
/// `Result<_, String>`, and not a method.
///
/// The gadgets are made again when the window's size or the page's layout
/// changed. The menus are detached and attached again when a checkmark is
/// not where the state has it (the cycle gadget chose the page, or a pick
/// was refused); items are ghosted and brought back in the attached strip.
macro_rules! dispatch {
    ($app:ident, $stage:ident, $menus:ident, $bar:ident, $slot:ident, $gadgets:ident, $event:expr) => {{
        let flow = $app.handle($event, &mut $gadgets);
        if let Some(keep_place) = $app.take_layout_due() {
            let top = $stage.list_top(&$gadgets).filter(|_| keep_place);
            // RemoveGList, then FreeGadgets and new gadgets in the same slot.
            drop($gadgets);
            $gadgets = $stage.dress(&mut $slot, $app.has_graph(), $app.page_index()).ok_or("cannot create the gadgets again")?;
            $app.placed(&mut $gadgets, keep_place, top);
        }
        let state = $app.menu_state();
        if !$stage.checks_match(&$bar, &state) {
            // ClearMenuStrip, then the flags and ResetMenuStrip.
            drop($bar);
            $bar = $stage.attach(&mut $menus, &state).ok_or("cannot attach the menus again")?;
        }
        $stage.ghost(&$bar, &state);
        flow
    }};
}
pub(crate) use dispatch;

/// Opens the monitor's window on `screen` and runs it until the user quits.
pub fn run(system: &System, libs: &UiLibs, screen: &Screen<'_>) -> Result<(), String> {
    let stage = Stage::open(system, libs, screen)?;
    let mut app = App::new(system, &stage, libs.has_requester());
    let mut menus = stage.menus()?;
    let mut bar = stage.attach(&mut menus, &app.menu_state()).ok_or("cannot attach the menus")?;
    let mut slot = None;
    let mut gadgets = stage.dress(&mut slot, app.has_graph(), app.page_index()).ok_or("cannot create the gadgets")?;
    app.start(&mut gadgets);
    loop {
        for event in stage.wait(&bar, &mut gadgets) {
            if dispatch!(app, stage, menus, bar, slot, gadgets, event) == Flow::Quit {
                return Ok(());
            }
        }
    }
}

pub struct App<'s, 'a> {
    system: &'a System,
    stage: &'s Stage<'a>,
    page: Page,
    /// Seconds between updates; zero when paused.
    rate: u8,
    /// Microseconds between updates when the self-test overrides `rate`.
    interval: Option<u32>,
    history: History,
    /// What the page was last seen to hold; the window shows the columns
    /// of it that fit.
    table: Table,
    totals: MemTotals,
    /// When memory was last sampled, and how much was free.
    sampled: Option<(t::timeval, u64)>,
    change: String,
    message: String,
    /// True while the graph on screen ends with the newest sample.
    graph_current: bool,
    has_requester: bool,
    /// The file Save writes to.
    save_name: CString,
    /// Set when the gadgets must be made again for a new size or page; true
    /// if the list is to keep its place. The caller, who owns them, does it.
    layout_due: Option<bool>,
}

impl<'s, 'a> App<'s, 'a> {
    /// The monitor on its first page; nothing is shown before `start`.
    pub fn new(system: &'a System, stage: &'s Stage<'a>, has_requester: bool) -> App<'s, 'a> {
        App {
            system,
            stage,
            page: Page::Tasks,
            rate: DEFAULT_RATE,
            interval: None,
            history: History::new(HISTORY),
            table: Table::new(&[]),
            totals: MemTotals::default(),
            sampled: None,
            change: String::new(),
            message: String::new(),
            graph_current: false,
            has_requester,
            save_name: SAVE_NAME.to_owned(),
            layout_due: None,
        }
    }

    /// Shows the first page in the new gadgets and starts the updates.
    pub fn start(&mut self, view: &mut Gadgets<'_>) {
        self.sample(view);
        self.refresh(false, view);
        self.arm();
    }

    pub fn handle(&mut self, event: Event, view: &mut Gadgets<'_>) -> Flow {
        match event {
            Event::Close | Event::Break | Event::Command(Command::Quit) => return Flow::Quit,
            Event::Resized => {
                if self.stage.outgrown(view) {
                    self.layout_due = Some(true);
                }
            }
            Event::Redraw => self.draw(view),
            Event::Page(index) => self.show(index, view),
            Event::Command(Command::Page(index)) => self.show(index.into(), view),
            Event::Update | Event::Command(Command::UpdateNow) => {
                self.sample(view);
                self.refresh(true, view);
            }
            Event::Tick => {
                self.message.clear();
                self.sample(view);
                self.refresh(true, view);
                self.arm();
            }
            Event::Command(Command::ClearGraph) => {
                // The item is ghosted on the other pages.
                if self.has_graph() {
                    self.history.clear();
                    self.graph_current = false;
                    self.sample(view);
                }
            }
            Event::Command(Command::Rate(rate)) => {
                self.rate = rate;
                self.arm();
                self.draw_status(view);
            }
            Event::Command(Command::Save) => {
                let path = self.save_name.clone();
                self.save_or_tell(&path, view);
            }
            Event::Command(Command::SaveAs) => {
                // The item is ghosted without asl.library.
                let asked = if self.has_requester { self.stage.ask_save_name(c"RAM:", c"sysmon.txt") } else { None };
                if let Some(path) = asked.filter(|path| self.save_or_tell(path, view)) {
                    self.save_name = path;
                }
            }
            Event::Command(Command::About) => {
                let text = format!(
                    "sysmon {}\nA system monitor for AmigaOS 2.04 and later.\n\nWritten in Rust with the Novus toolchain;\nit talks to the system through amiga-sys.",
                    env!("CARGO_PKG_VERSION")
                );
                self.stage.inform(c"About sysmon", &CString::new(text).unwrap_or_default());
            }
        }
        Flow::Continue
    }

    // ---- State ----

    pub fn page(&self) -> Page {
        self.page
    }

    pub fn page_index(&self) -> usize {
        Page::ALL.iter().position(|candidate| *candidate == self.page).unwrap_or(0)
    }

    /// True on the page that shares the window with the graph.
    pub fn has_graph(&self) -> bool {
        self.page == Page::Memory
    }

    pub fn rate(&self) -> u8 {
        self.rate
    }

    /// The file Save writes to.
    pub fn save_name(&self) -> &CStr {
        &self.save_name
    }

    /// What the menus must show now.
    pub fn menu_state(&self) -> MenuState {
        MenuState { page: self.page_index() as u8, rate: self.rate, requester: self.has_requester, graph: self.has_graph() }
    }

    /// Whether the gadgets must be made again, and if so whether the list
    /// keeps its place; asked once for each time it became due.
    pub fn take_layout_due(&mut self) -> Option<bool> {
        self.layout_due.take()
    }

    /// The page's rows and column titles, whole.
    pub fn rows(&self) -> Vec<String> {
        self.table.lines()
    }

    pub fn header(&self) -> String {
        self.table.header()
    }

    /// The column titles as the window shows them.
    pub fn shown_header(&self, view: &Gadgets<'_>) -> String {
        self.table.header_within(self.stage.columns(view))
    }

    pub fn samples(&self) -> usize {
        self.history.len()
    }

    /// Makes updates come every `micros` microseconds, whatever the rate.
    pub fn override_interval(&mut self, micros: u32) {
        self.interval = Some(micros);
        self.arm();
    }

    fn arm(&mut self) {
        self.stage.set_interval(self.interval.unwrap_or(self.rate as u32 * 1_000_000));
    }

    /// Shows the page with this index, whether the cycle gadget or the
    /// menu chose it: the other of the two follows.
    fn show(&mut self, index: usize, view: &mut Gadgets<'_>) {
        let Some(&page) = Page::ALL.get(index) else { return };
        let had_graph = self.has_graph();
        self.page = page;
        if had_graph != self.has_graph() {
            // The list makes room for the graph, or takes it back: new gadgets, which
            // show the page, and then `placed`.
            self.layout_due = Some(false);
        } else {
            self.stage.set_page(view, index);
            self.refresh(false, view);
        }
    }

    /// Fills the gadgets that were made anew where the layout puts them:
    /// the list gets its rows, the page's as they are now unless it keeps
    /// its place at row `top`, and the rest is drawn.
    pub fn placed(&mut self, view: &mut Gadgets<'_>, keep_place: bool, top: Option<u32>) {
        if !keep_place {
            self.table = self.system.gather(self.page).table(&self.system.grouping);
        }
        self.stage.set_rows(view, &self.table.lines_within(self.stage.columns(view)), top);
        self.draw(view);
    }

    // ---- Reading the system ----

    /// Notes how much memory is free now, for the status line and the graph.
    fn sample(&mut self, view: &Gadgets<'_>) {
        self.totals = self.system.mem_totals();
        let free = self.totals.chip_free as u64 + self.totals.fast_free as u64;
        let now = self.system.clock().now;
        if let Some((then, before)) = self.sampled {
            let micros = self.system.elapsed_micros(&then, &now);
            self.change = model::change_text(&self.system.grouping, before, free, micros);
        }
        self.sampled = Some((now, free));
        self.history.push(Sample {
            chip: graph::permille(self.totals.chip_free, self.totals.chip_total),
            fast: graph::permille(self.totals.fast_free, self.totals.fast_total),
        });
        if self.has_graph() && self.layout_due.is_none() {
            self.draw_graph(!self.graph_current, view);
        } else {
            self.graph_current = false;
        }
    }

    /// Reads the page's data again and shows what changed. The list keeps
    /// its place when `same_view` says it shows the same page as before
    /// (GadTools V39 can say where it is; before that it goes to the top).
    fn refresh(&mut self, same_view: bool, view: &mut Gadgets<'_>) {
        let table = self.system.gather(self.page).table(&self.system.grouping);
        if table != self.table || !same_view {
            let top = self.stage.list_top(view).filter(|_| same_view);
            self.table = table;
            self.draw_header(view);
            self.stage.set_rows(view, &self.table.lines_within(self.stage.columns(view)), top);
        }
        self.draw_status(view);
    }

    // ---- Drawing ----

    /// Draws everything that is not a gadget.
    fn draw(&mut self, view: &Gadgets<'_>) {
        self.draw_header(view);
        self.draw_status(view);
        if self.has_graph() {
            self.draw_graph(true, view);
        }
    }

    fn draw_header(&self, view: &Gadgets<'_>) {
        self.stage.text(view.layout().rect(Part::Header), &self.shown_header(view), Pen::Highlight);
    }

    /// The status line as the window shows it: a message, or as many of
    /// the status fields as fit.
    pub fn status(&self, view: &Gadgets<'_>) -> String {
        if !self.message.is_empty() {
            return self.message.clone();
        }
        let fields = model::status_fields(&self.system.grouping, self.system.clock().uptime, &self.totals, &self.change, self.rate);
        join_within(&fields, self.stage.status_columns(view))
    }

    fn draw_status(&self, view: &Gadgets<'_>) {
        self.stage.text(view.layout().rect(Part::Status), &self.status(view), Pen::Text);
    }

    /// Draws the history graph: all of it, or, when what is on screen ends
    /// with the sample before the newest, scrolled left by one step with
    /// the newest piece added.
    fn draw_graph(&mut self, all: bool, view: &Gadgets<'_>) {
        let (layout, ui) = (view.layout(), self.stage);
        let (Some(frame), Some(plot)) = (layout.get(Part::Graph), layout.get(Part::Plot)) else { return };
        let shown = if all {
            ui.frame(frame);
            ui.text(layout.rect(Part::ChipLegend), LEGENDS[0], Pen::Shine);
            ui.text(layout.rect(Part::FastLegend), LEGENDS[1], Pen::Fill);
            ui.fill(plot, Pen::Background);
            graph::visible(plot.w)
        } else {
            ui.scroll_left(plot, graph::STEP);
            2
        };
        let samples: Vec<Sample> = self.history.latest(shown).collect();
        let x_of = |index: usize| plot.right() - (samples.len() - 1 - index) as i16 * graph::STEP;
        for (pen, chip) in [(Pen::Fill, false), (Pen::Shine, true)] {
            let share = |sample: &Sample| if chip { sample.chip } else { sample.fast };
            let point = |index: usize| (x_of(index), plot.y + graph::level(share(&samples[index]), plot.h));
            for index in 0..samples.len() {
                ui.line(point(index.saturating_sub(1)), point(index), pen);
            }
        }
        self.graph_current = true;
    }

    // ---- Saving ----

    /// Writes the report to `path` and says so in the status line.
    pub fn save(&mut self, path: &CStr, view: &Gadgets<'_>) -> Result<usize, String> {
        let written = write_file(self.system, path, &report(self.system))?;
        self.message = format!("Saved {} bytes to {}", self.system.grouping.number(written as u64), latin1(path.to_bytes()));
        self.draw_status(view);
        Ok(written)
    }

    /// Saves, and tells the user in a requester if that failed. True if saved.
    fn save_or_tell(&mut self, path: &CStr, view: &Gadgets<'_>) -> bool {
        let saved = self.save(path, view);
        if let Err(error) = &saved {
            // The requester's text is a format string: a percent sign is written twice.
            let text = CString::new(to_latin1(&error.replace('%', "%%"))).unwrap_or_default();
            self.stage.inform(c"sysmon", &text);
        }
        saved.is_ok()
    }
}
