//! The monitor itself: which page is shown, when it is read again, what
//! the window's own drawing looks like, and the text report. No `unsafe`:
//! the system is read through `sys` and the window driven through `ui`.

use crate::fmt::{Table, duration, join_within, latin1, to_latin1};
use crate::graph::{self, History, Sample};
use crate::layout::{Command, DEFAULT_RATE, Part};
use crate::model::{self, MemTotals, Page};
use crate::sys::System;
use crate::ui::{Event, LEGENDS, Pen, Ui};
use amiga_layout::Rect;
use amiga_sys::dos::OpenMode;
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

pub struct App<'a> {
    system: &'a System,
    pub ui: Ui<'a>,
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
}

impl<'a> App<'a> {
    pub fn new(system: &'a System, ui: Ui<'a>, has_requester: bool) -> App<'a> {
        let mut app = App {
            system,
            ui,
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
        };
        app.sample();
        app.refresh(false);
        app.arm();
        app
    }

    pub fn run(&mut self) {
        loop {
            for event in self.ui.wait() {
                if self.handle(event) == Flow::Quit {
                    return;
                }
            }
        }
    }

    pub fn handle(&mut self, event: Event) -> Flow {
        match event {
            Event::Close | Event::Break | Event::Command(Command::Quit) => return Flow::Quit,
            Event::Resized => {
                if self.ui.outgrown() && !self.relayout(true) {
                    return Flow::Quit;
                }
            }
            Event::Redraw => self.draw(),
            Event::Page(index) => {
                if let Some(&page) = Page::ALL.get(index) {
                    return self.show(page);
                }
            }
            Event::Update => {
                self.sample();
                self.refresh(true);
            }
            Event::Tick => {
                self.message.clear();
                self.sample();
                self.refresh(true);
                self.arm();
            }
            Event::Command(Command::Rate(rate)) => {
                self.rate = rate;
                self.arm();
                self.draw_status();
            }
            Event::Command(Command::Save) => self.save_as(),
            Event::Command(Command::About) => self.ui.inform(
                c"About sysmon",
                c"sysmon, a system monitor for AmigaOS 2.04 and later.\n\nWritten in Rust with the Novus toolchain;\nit talks to the system through amiga-sys.",
            ),
        }
        Flow::Continue
    }

    // ---- State ----

    pub fn page(&self) -> Page {
        self.page
    }

    pub fn rate(&self) -> u8 {
        self.rate
    }

    /// The page's rows and column titles, whole.
    pub fn rows(&self) -> Vec<String> {
        self.table.lines()
    }

    pub fn header(&self) -> String {
        self.table.header()
    }

    /// The column titles as the window shows them.
    pub fn shown_header(&self) -> String {
        self.table.header_within(self.ui.columns())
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
        self.ui.set_interval(self.interval.unwrap_or(self.rate as u32 * 1_000_000));
    }

    fn show(&mut self, page: Page) -> Flow {
        let had_graph = self.page == Page::Memory;
        self.page = page;
        self.ui.set_page(Page::ALL.iter().position(|candidate| *candidate == page).unwrap_or(0));
        if had_graph != (page == Page::Memory) {
            // The list makes room for the graph, or takes it back.
            if !self.relayout(false) {
                return Flow::Quit;
            }
        }
        self.refresh(false);
        Flow::Continue
    }

    /// Places everything again for the window's size and page: the gadgets
    /// are made anew where the layout puts them, the list gets its rows
    /// back, at the row it showed if `keep_place`, and the rest is drawn.
    fn relayout(&mut self, keep_place: bool) -> bool {
        let top = self.ui.list_top().filter(|_| keep_place);
        if !self.ui.relayout(self.page == Page::Memory) {
            eprintln!("sysmon: cannot create the gadgets again");
            return false;
        }
        self.ui.set_rows(&self.table.lines_within(self.ui.columns()), top);
        self.draw();
        true
    }

    // ---- Reading the system ----

    /// Notes how much memory is free now, for the status line and the graph.
    fn sample(&mut self) {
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
        if self.page == Page::Memory {
            self.draw_graph(!self.graph_current);
        } else {
            self.graph_current = false;
        }
    }

    /// Reads the page's data again and shows what changed. The list keeps
    /// its place when `same_view` says it shows the same page as before
    /// (GadTools V39 can say where it is; before that it goes to the top).
    fn refresh(&mut self, same_view: bool) {
        let table = self.system.gather(self.page).table(&self.system.grouping);
        if table != self.table || !same_view {
            let top = self.ui.list_top().filter(|_| same_view);
            self.table = table;
            self.draw_header();
            self.ui.set_rows(&self.table.lines_within(self.ui.columns()), top);
        }
        self.draw_status();
    }

    // ---- Drawing ----

    /// Draws everything that is not a gadget.
    fn draw(&mut self) {
        self.draw_header();
        self.draw_status();
        if self.page == Page::Memory {
            self.draw_graph(true);
        }
    }

    fn draw_header(&self) {
        self.ui.text(self.ui.layout().rect(Part::Header), &self.shown_header(), Pen::Highlight);
    }

    /// The status line as the window shows it: a message, or as many of
    /// the status fields as fit.
    pub fn status(&self) -> String {
        if !self.message.is_empty() {
            return self.message.clone();
        }
        let fields = model::status_fields(&self.system.grouping, self.system.clock().uptime, &self.totals, &self.change, self.rate);
        join_within(&fields, self.ui.status_columns())
    }

    fn draw_status(&self) {
        self.ui.text(self.ui.layout().rect(Part::Status), &self.status(), Pen::Text);
    }

    /// The area the curves are drawn in, when the page has a graph.
    pub fn plot_area(&self) -> Option<Rect> {
        self.ui.layout().get(Part::Plot)
    }

    /// Draws the history graph: all of it, or, when what is on screen ends
    /// with the sample before the newest, scrolled left by one step with
    /// the newest piece added.
    fn draw_graph(&mut self, all: bool) {
        let layout = self.ui.layout();
        let (Some(frame), Some(plot)) = (layout.get(Part::Graph), layout.get(Part::Plot)) else { return };
        let ui = &self.ui;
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
    pub fn save(&mut self, path: &CStr) -> Result<usize, String> {
        let written = write_file(self.system, path, &report(self.system))?;
        self.message = format!("Saved {} bytes to {}", self.system.grouping.number(written as u64), latin1(path.to_bytes()));
        self.draw_status();
        Ok(written)
    }

    fn save_as(&mut self) {
        let path = if self.has_requester {
            self.ui.ask_save_name(c"RAM:", c"sysmon.txt")
        } else {
            // No asl.library (it is on disk): a fixed name is better than no report.
            Some(c"RAM:sysmon.txt".to_owned())
        };
        let Some(path) = path else { return };
        if let Err(error) = self.save(&path) {
            // The requester's text is a format string: a percent sign is written twice.
            let text = CString::new(to_latin1(&error.replace('%', "%%"))).unwrap_or_default();
            self.ui.inform(c"sysmon", &text);
        }
    }
}
