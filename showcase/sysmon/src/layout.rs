//! Where things go in the window: one `amiga::layout` tree of rows and
//! columns whose leaves are as large as the measured fonts and texts need,
//! placed in the window's inner area when it opens and after each resize.
//! Also the menus: the commands they stand for, where Intuition counts each
//! item, and what they must show of the program's state. Nothing here
//! touches the system.

use crate::graph;
use crate::model::Page;
use amiga::layout::{Node, Rect, Size, column, leaf, row, space, spacer};
use std::ffi::CStr;

/// What has a place in the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    /// The cycle gadget that chooses the page.
    Cycle,
    /// The Update button.
    Update,
    /// The column titles, above the list's text.
    Header,
    /// The list view.
    List,
    /// The frame around the history graph, on the page that has one.
    Graph,
    /// Inside the graph's frame: the two legends and the curves.
    ChipLegend,
    FastLegend,
    Plot,
    Status,
}

/// The sizes the layout depends on, all measured: the gadgets' in the
/// screen's font, the texts' in the fixed-width font the rows are shown in.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Metrics {
    /// Character cell of the fixed-width font.
    pub cell: Size,
    pub baseline: i16,
    /// The cycle gadget with its longest label, and the button with its label.
    pub cycle: Size,
    pub button: Size,
    /// The width of the widest line the list and the titles show whole.
    pub text_w: i16,
    /// The width of the status line.
    pub status_w: i16,
    /// The widths of the graph's two legends.
    pub legend: [i16; 2],
}

/// Space around the window's content and between its parts; less between
/// the titles and the list they belong to.
const MARGIN: i16 = 4;
const GAP: i16 = 3;
const TITLE_GAP: i16 = 2;
/// A list view's frame and margin left and right of its rows, the width of
/// its scroll bar (given to GadTools as `GTLV_ScrollWidth`), and its frame
/// and margin above and below the rows together.
pub const LIST_INSET: i16 = 4;
pub const LIST_SCROLLER: i16 = 16;
const LIST_FRAME_H: i16 = 4;
const MIN_ROWS: i16 = 3;
/// The most rows the list shows on the page it shares with the graph.
const ROWS_BESIDE_GRAPH: i16 = 8;
/// The bevel box around the graph and the margin inside it.
const GRAPH_FRAME: i16 = 3;
const PLOT_ROWS: i16 = 3;

impl Metrics {
    /// The window: the page chooser and the button, the column titles over
    /// the list's text, the list, the graph on the page that has one, and
    /// the status line. Spare width goes to everything but the two gadgets
    /// of the top row. Spare height goes to the list, in whole rows; with
    /// the graph the two share it, the list up to eight rows.
    pub fn window(&self, graph: bool) -> Node<Part> {
        let line = |part: Part, w: i16| leaf(part, Size { w, h: self.cell.h });
        let blank = |w: i16| space(Size { w, h: 0 });
        let list = column([
            row([blank(LIST_INSET), line(Part::Header, self.text_w).grow(1), blank(LIST_INSET + LIST_SCROLLER)]),
            leaf(Part::List, Size { w: self.text_w + 2 * LIST_INSET + LIST_SCROLLER, h: MIN_ROWS * self.cell.h + LIST_FRAME_H }).grow(1),
        ])
        .gap(TITLE_GAP)
        .grow(1)
        .step(Size { w: 1, h: self.cell.h });
        let mut parts = vec![row([leaf(Part::Cycle, self.cycle), spacer(), leaf(Part::Update, self.button)]).gap(GAP)];
        if graph {
            let most = list.min().h + (ROWS_BESIDE_GRAPH - MIN_ROWS) * self.cell.h;
            parts.push(list.at_most(Size { w: i16::MAX, h: most }));
            let inside = column([
                row([line(Part::ChipLegend, self.legend[0]), line(Part::FastLegend, self.legend[1]), spacer()]).gap(2 * self.cell.w),
                leaf(Part::Plot, Size { w: 2 * graph::STEP, h: PLOT_ROWS * self.cell.h }).grow(1),
            ]);
            parts.push(inside.pad(GRAPH_FRAME).gap(1).named(Part::Graph).grow(1));
        } else {
            parts.push(list);
        }
        parts.push(line(Part::Status, self.status_w));
        column(parts).pad(MARGIN).gap(GAP)
    }

    /// The smallest inner area of the window in which every page fits.
    pub fn min_inner(&self) -> Size {
        self.window(true).min()
    }
}

/// Where each part is, for one size of the window.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Layout(Vec<(Part, Rect)>);

impl Layout {
    /// Places the window's parts in `inner`, its area inside the border.
    pub fn new(metrics: &Metrics, graph: bool, inner: Rect) -> Layout {
        Layout(metrics.window(graph).rects(inner))
    }

    /// The rectangle of a part; `None` for the graph's on a page without one.
    pub fn get(&self, part: Part) -> Option<Rect> {
        self.0.iter().find(|(candidate, _)| *candidate == part).map(|(_, rect)| *rect)
    }

    /// As `get`, with an empty rectangle for a part that is not there.
    pub fn rect(&self, part: Part) -> Rect {
        self.get(part).unwrap_or_default()
    }

    /// How many characters of the fixed-width font the titles and the rows
    /// of the list have room for.
    pub fn columns(&self, metrics: &Metrics) -> usize {
        (self.rect(Part::Header).w / metrics.cell.w.max(1)).max(0) as usize
    }

    /// What is wrong with the layout, if anything: a part that reaches out
    /// of `inner`, is smaller than its measured minimum, or lies over
    /// another (the graph's own parts lie in its frame).
    pub fn fault(&self, metrics: &Metrics, inner: Rect) -> Option<String> {
        let mut smallest = Vec::new();
        metrics.window(self.get(Part::Graph).is_some()).leaves(&mut |part: &Part, min: Size| smallest.push((*part, min)));
        for (index, &(part, rect)) in self.0.iter().enumerate() {
            let min = smallest.iter().find(|(candidate, _)| *candidate == part).map(|(_, min)| *min)?;
            if rect.w < min.w || rect.h < min.h {
                return Some(format!("{part:?} at {rect:?} is smaller than its minimum {min:?}"));
            }
            if !inner.contains(&rect) {
                return Some(format!("{part:?} at {rect:?} reaches out of {inner:?}"));
            }
            for &(other, taken) in &self.0[index + 1..] {
                let framed = part == Part::Graph && rect.inset(GRAPH_FRAME).contains(&taken);
                if rect.intersects(&taken) && !framed {
                    return Some(format!("{part:?} at {rect:?} lies over {other:?} at {taken:?}"));
                }
            }
        }
        None
    }
}

// ---- Menus ----

/// What a menu item asks for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    /// Write the report to the file it was last saved to.
    Save,
    /// Ask for a file name, then write the report to it.
    SaveAs,
    About,
    Quit,
    /// Show the page with this index.
    Page(u8),
    UpdateNow,
    /// Forget the memory history the graph shows.
    ClearGraph,
    /// Seconds between updates; zero pauses them.
    Rate(u8),
}

#[derive(Clone, Copy, Debug)]
pub enum Entry {
    Title(&'static CStr),
    /// A label, its Amiga-key shortcut and its command; an item without a
    /// command is the parent of the sub-items that follow.
    Item(&'static CStr, Option<&'static CStr>, Option<Command>),
    Sub(&'static CStr, &'static CStr, Command),
    Bar,
}

impl Entry {
    pub fn command(&self) -> Option<Command> {
        match *self {
            Entry::Item(_, _, command) => command,
            Entry::Sub(_, _, command) => Some(command),
            Entry::Title(_) | Entry::Bar => None,
        }
    }
}

const fn page(index: usize) -> Entry {
    Entry::Item(Page::ALL[index].label(), None, Some(Command::Page(index as u8)))
}

/// The menus, in the order of the Amiga User Interface Style Guide:
/// Project, the program's own, Settings. The pages exclude each other, and
/// so do the rates: one of each is checked.
pub const MENUS: [Entry; 26] = [
    Entry::Title(c"Project"),
    Entry::Item(c"Save", Some(c"S"), Some(Command::Save)),
    Entry::Item(c"Save As...", Some(c"A"), Some(Command::SaveAs)),
    Entry::Bar,
    Entry::Item(c"About...", Some(c"?"), Some(Command::About)),
    Entry::Bar,
    Entry::Item(c"Quit Sysmon...", Some(c"Q"), Some(Command::Quit)),
    Entry::Title(c"View"),
    page(0),
    page(1),
    page(2),
    page(3),
    page(4),
    page(5),
    page(6),
    page(7),
    page(8),
    Entry::Bar,
    Entry::Item(c"Update Now", Some(c"U"), Some(Command::UpdateNow)),
    Entry::Item(c"Clear Graph", None, Some(Command::ClearGraph)),
    Entry::Title(c"Settings"),
    Entry::Item(c"Update Rate", None, None),
    Entry::Sub(c"Every Second", c"1", Command::Rate(1)),
    Entry::Sub(c"Every 2 Seconds", c"2", Command::Rate(2)),
    Entry::Sub(c"Every 5 Seconds", c"5", Command::Rate(5)),
    Entry::Sub(c"Paused", c"0", Command::Rate(0)),
];

/// The rate checked when the program starts.
pub const DEFAULT_RATE: u8 = 2;

/// Intuition's `NOSUB`: the sub-item ordinal of an item that is none.
pub const NO_SUB: u16 = 31;

/// An entry of [`MENUS`] with what identifies it: the number GadTools keeps
/// with the item (`nm_UserData`; zero for a title or a bar), and the
/// ordinals of its menu, item and sub-item, from which Intuition's
/// `FULLMENUNUM` makes its menu number. A title has no such place.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub entry: Entry,
    pub id: u32,
    pub place: Option<(u16, u16, u16)>,
}

pub fn specs() -> impl Iterator<Item = Spec> {
    // Ordinals of the entry before: none yet.
    let (mut menu, mut item, mut sub) = (u16::MAX, u16::MAX, u16::MAX);
    MENUS.iter().enumerate().map(move |(index, &entry)| {
        match entry {
            Entry::Title(_) => (menu, item) = (menu.wrapping_add(1), u16::MAX),
            Entry::Item(..) | Entry::Bar => (item, sub) = (item.wrapping_add(1), u16::MAX),
            Entry::Sub(..) => sub = sub.wrapping_add(1),
        }
        match entry {
            Entry::Title(_) => Spec { entry, id: 0, place: None },
            Entry::Bar => Spec { entry, id: 0, place: Some((menu, item, NO_SUB)) },
            Entry::Item(..) => Spec { entry, id: index as u32 + 1, place: Some((menu, item, NO_SUB)) },
            Entry::Sub(..) => Spec { entry, id: index as u32 + 1, place: Some((menu, item, sub)) },
        }
    })
}

/// The command of the item GadTools keeps this number with.
pub fn command(id: u32) -> Option<Command> {
    MENUS.get((id as usize).checked_sub(1)?)?.command()
}

/// Where the item of a command is: its menu, item and sub-item ordinals.
pub fn place(command: Command) -> Option<(u16, u16, u16)> {
    specs().find(|spec| spec.entry.command() == Some(command))?.place
}

/// True for the commands whose items carry a checkmark.
pub fn checks(command: Command) -> bool {
    matches!(command, Command::Page(_) | Command::Rate(_))
}

/// `MutualExclude` of a command's item: a bit for each other page beside a
/// page, each other rate beside a rate, at its ordinal among its siblings.
pub fn exclude(command: Command) -> i32 {
    let rivals = |other: Command| other != command && matches!((command, other), (Command::Page(_), Command::Page(_)) | (Command::Rate(_), Command::Rate(_)));
    specs()
        .filter(|spec| spec.entry.command().is_some_and(rivals))
        .filter_map(|spec| spec.place)
        .fold(0, |mask, (_, item, sub)| mask | 1 << if sub == NO_SUB { item } else { sub })
}

/// What the menus must show of the program's state: which page and which
/// rate are checked, and which items cannot be used now and are ghosted.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MenuState {
    pub page: u8,
    pub rate: u8,
    /// A file requester can be had: `asl.library` is there.
    pub requester: bool,
    /// The page shown has the graph.
    pub graph: bool,
}

impl MenuState {
    /// Whether the item of a command is checked; `None` if it has no checkmark.
    pub fn checked(&self, command: Command) -> Option<bool> {
        match command {
            Command::Page(page) => Some(page == self.page),
            Command::Rate(rate) => Some(rate == self.rate),
            _ => None,
        }
    }

    pub fn enabled(&self, command: Command) -> bool {
        match command {
            Command::SaveAs => self.requester,
            Command::ClearGraph => self.graph,
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOPAZ: Metrics = Metrics {
        cell: Size { w: 8, h: 8 },
        baseline: 6,
        cycle: Size { w: 200, h: 14 },
        button: Size { w: 80, h: 14 },
        text_w: 320,
        status_w: 400,
        legend: [80, 168],
    };
    const BIG: Metrics = Metrics {
        cell: Size { w: 10, h: 16 },
        baseline: 12,
        cycle: Size { w: 260, h: 21 },
        button: Size { w: 110, h: 21 },
        text_w: 890,
        status_w: 660,
        legend: [100, 210],
    };

    #[test]
    fn the_minimum_is_the_measured_sizes() {
        // Width: the status line is the widest part; height: gadget row, titles and three
        // rows, the graph (legend and three rows in its frame) and the status line.
        let list = 8 + 2 + 28;
        assert_eq!(TOPAZ.min_inner(), Size { w: 400 + 8, h: 4 + 14 + 3 + list + 3 + (3 + 8 + 1 + 24 + 3) + 3 + 8 + 4 });
        assert_eq!(TOPAZ.window(false).min(), Size { w: 408, h: 4 + 14 + 3 + list + 3 + 8 + 4 });
        // The list with its frame and scroll bar is the widest part here.
        assert_eq!(BIG.min_inner().w, 890 + 2 * LIST_INSET + LIST_SCROLLER + 8);
    }

    #[test]
    fn every_part_fits_from_the_minimum_size_up() {
        for metrics in [TOPAZ, BIG] {
            let min = metrics.min_inner();
            for (extra_w, extra_h) in [(0, 0), (1, 1), (37, 5), (300, 200), (900, 700)] {
                let inner = Rect { x: 4, y: 11, w: min.w + extra_w, h: min.h + extra_h };
                for graph in [false, true] {
                    let layout = Layout::new(&metrics, graph, inner);
                    assert_eq!(layout.fault(&metrics, inner), None, "{inner:?} graph {graph}");
                    assert_eq!(layout.get(Part::Graph).is_some(), graph);
                    assert_eq!(layout.get(Part::Plot).is_some(), graph);
                    // The list shows whole rows, with the titles right above it.
                    let list = layout.rect(Part::List);
                    assert_eq!((list.h - LIST_FRAME_H) % metrics.cell.h, 0, "{list:?}");
                    assert_eq!(list.y, layout.rect(Part::Header).bottom() + 1 + TITLE_GAP);
                }
            }
            // Too small by more than the margin is a fault: the status line reaches out.
            let inner = Rect { x: 4, y: 11, w: min.w, h: min.h - MARGIN - 1 };
            assert!(Layout::new(&metrics, true, inner).fault(&metrics, inner).is_some());
        }
    }

    #[test]
    fn spare_room_goes_to_the_list_and_the_graph() {
        let min = TOPAZ.min_inner();
        let at = |w: i16, h: i16, graph: bool| Layout::new(&TOPAZ, graph, Rect { x: 4, y: 11, w, h });
        let (small, large) = (at(min.w, min.h, true), at(min.w + 100, min.h + 60, true));
        // The gadgets keep their size; the button stays at the right edge.
        assert_eq!(large.rect(Part::Cycle), small.rect(Part::Cycle));
        assert_eq!(large.rect(Part::Update), Rect { x: small.rect(Part::Update).x + 100, ..small.rect(Part::Update) });
        assert_eq!(large.rect(Part::Update).right(), 4 + min.w + 100 - 1 - MARGIN);
        // The list takes its half of the height in whole rows and the graph the rest.
        assert_eq!(large.rect(Part::List), Rect { w: small.rect(Part::List).w + 100, h: small.rect(Part::List).h + 24, ..small.rect(Part::List) });
        assert_eq!(large.rect(Part::Graph).h, small.rect(Part::Graph).h + 36);
        assert_eq!(large.rect(Part::Plot).h, small.rect(Part::Plot).h + 36);
        assert_eq!(large.rect(Part::Status).y, small.rect(Part::Status).y + 60);
        assert_eq!(large.rect(Part::Status).h, 8);
        // The frame is the group's rectangle, its parts inside the bevel.
        assert!(large.rect(Part::Graph).inset(GRAPH_FRAME).contains(&large.rect(Part::Plot)));
        // Beside the graph the list stops at eight rows; the graph has the rest.
        let tall = at(min.w, min.h + 700, true);
        assert_eq!(tall.rect(Part::List).h, ROWS_BESIDE_GRAPH * 8 + LIST_FRAME_H);
        assert_eq!(tall.rect(Part::Graph).h, small.rect(Part::Graph).h + 700 - 5 * 8);
        // Without the graph the list has all of it, in whole rows; the status line follows it.
        let alone = at(min.w, min.h + 60, false);
        // The graph's 39 lines and its gap and the 60 more are 102: twelve rows of 8.
        assert_eq!(alone.rect(Part::List).h, small.rect(Part::List).h + 96);
        assert_eq!(alone.rect(Part::Status).y, alone.rect(Part::List).bottom() + 1 + GAP);
    }

    #[test]
    fn titles_stand_over_the_lists_text() {
        let min = TOPAZ.min_inner();
        for extra in [0, 13, 200] {
            let layout = Layout::new(&TOPAZ, false, Rect { x: 4, y: 11, w: min.w + extra, h: min.h });
            let (header, list) = (layout.rect(Part::Header), layout.rect(Part::List));
            assert_eq!(header.x, list.x + LIST_INSET);
            assert_eq!(header.right(), list.right() - LIST_INSET - LIST_SCROLLER);
            assert_eq!(layout.columns(&TOPAZ), ((list.w - 2 * LIST_INSET - LIST_SCROLLER) / 8) as usize);
        }
        assert_eq!(Layout::default().columns(&TOPAZ), 0);
    }

    #[test]
    fn menu_items_are_where_intuition_counts_them() {
        assert_eq!(place(Command::Save), Some((0, 0, NO_SUB)));
        // The separator bars are items 2 and 4.
        assert_eq!(place(Command::About), Some((0, 3, NO_SUB)));
        assert_eq!(place(Command::Quit), Some((0, 5, NO_SUB)));
        for index in 0..Page::ALL.len() as u8 {
            assert_eq!(place(Command::Page(index)), Some((1, index.into(), NO_SUB)));
        }
        assert_eq!(place(Command::Page(9)), None);
        assert_eq!(place(Command::UpdateNow), Some((1, 10, NO_SUB)));
        assert_eq!(place(Command::Rate(1)), Some((2, 0, 0)));
        assert_eq!(place(Command::Rate(0)), Some((2, 0, 3)));
        assert_eq!(place(Command::Rate(DEFAULT_RATE)), Some((2, 0, 1)));
        // Every command has one item, found again by the number kept with it.
        let commands: Vec<Command> = specs().filter_map(|spec| spec.entry.command()).collect();
        assert_eq!(commands.len(), 19);
        for spec in specs() {
            assert_eq!(command(spec.id), spec.entry.command());
            assert_eq!(spec.place.is_none(), matches!(spec.entry, Entry::Title(_)));
            if let Some(wanted) = spec.entry.command() {
                assert_eq!(commands.iter().filter(|command| **command == wanted).count(), 1);
                assert_eq!(place(wanted), spec.place);
            }
        }
        assert_eq!((command(0), command(1), command(2), command(27)), (None, None, Some(Command::Save), None));
    }

    #[test]
    fn pages_and_rates_exclude_their_own_kind() {
        assert_eq!(exclude(Command::Page(0)), 0b1_1111_1110);
        assert_eq!(exclude(Command::Page(8)), 0b0_1111_1111);
        assert_eq!(exclude(Command::Rate(2)), 0b1101);
        assert_eq!(exclude(Command::Save), 0);
        let state = MenuState { page: 1, rate: 0, requester: false, graph: true };
        assert_eq!((state.checked(Command::Page(1)), state.checked(Command::Page(2)), state.checked(Command::Quit)), (Some(true), Some(false), None));
        assert_eq!((state.checked(Command::Rate(0)), state.checked(Command::Rate(2))), (Some(true), Some(false)));
        assert!(!state.enabled(Command::SaveAs) && state.enabled(Command::ClearGraph) && state.enabled(Command::Save));
        assert!(!MenuState { graph: false, ..state }.enabled(Command::ClearGraph));
        // One checkmark for each kind, whatever the state.
        for command in specs().filter_map(|spec| spec.entry.command()) {
            assert_eq!(checks(command), state.checked(command).is_some());
        }
    }
}
