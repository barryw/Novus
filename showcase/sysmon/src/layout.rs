//! Where things go in the window: one `amiga-layout` tree of rows and
//! columns whose leaves are as large as the measured fonts and texts need,
//! placed in the window's inner area when it opens and after each resize.
//! Also the menus with the commands they stand for. Nothing here touches the
//! system.

use crate::graph;
use amiga_layout::{Node, Rect, Size, column, leaf, row, spacer};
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

/// Space around the window's content and between its parts.
const MARGIN: i16 = 4;
const GAP: i16 = 3;
/// A list view's frame and margin left and right of its rows, the width of
/// its scroll bar (given to GadTools as `GTLV_ScrollWidth`), and its frame
/// and margin above and below the rows together.
pub const LIST_INSET: i16 = 4;
pub const LIST_SCROLLER: i16 = 16;
const LIST_FRAME_H: i16 = 4;
const MIN_ROWS: i16 = 3;
/// The bevel box around the graph and the margin inside it.
const GRAPH_FRAME: i16 = 3;
const PLOT_ROWS: i16 = 3;

impl Metrics {
    /// The smallest size of a part.
    pub fn min(&self, part: Part) -> Size {
        let line = |w: i16| Size { w, h: self.cell.h };
        match part {
            Part::Cycle => self.cycle,
            Part::Update => self.button,
            Part::Header => line(self.text_w),
            Part::List => Size { w: self.text_w + 2 * LIST_INSET + LIST_SCROLLER, h: MIN_ROWS * self.cell.h + LIST_FRAME_H },
            Part::Graph => self.graph().min(),
            Part::ChipLegend => line(self.legend[0]),
            Part::FastLegend => line(self.legend[1]),
            Part::Plot => Size { w: 2 * graph::STEP, h: PLOT_ROWS * self.cell.h },
            Part::Status => line(self.status_w),
        }
    }

    fn leaf(&self, part: Part) -> Node<Part> {
        leaf(part, self.min(part))
    }

    /// The window: the page chooser and the button, the column titles over
    /// the list's text, the list, the graph on the page that has one, and
    /// the status line. Spare height goes to the list and the graph, spare
    /// width to everything but the two gadgets of the top row.
    pub fn window(&self, graph: bool) -> Node<Part> {
        // amiga-layout: there is no blank of a fixed size and no margin for one child, so the
        // titles are lined up with the list's text by a row with a spacer made rigid on each side.
        let blank = |w: i16| spacer().grow(0).at_least(Size { w, h: 0 });
        let mut parts = vec![
            row([self.leaf(Part::Cycle), spacer(), self.leaf(Part::Update)]).gap(GAP),
            row([blank(LIST_INSET), self.leaf(Part::Header).grow(1), blank(LIST_INSET + LIST_SCROLLER)]),
            self.leaf(Part::List).grow(1),
        ];
        if graph {
            parts.push(self.leaf(Part::Graph).grow(1));
        }
        parts.push(self.leaf(Part::Status));
        column(parts).pad(MARGIN).gap(GAP)
    }

    /// The inside of the graph's frame: the legends over the curves.
    fn graph(&self) -> Node<Part> {
        column([
            row([self.leaf(Part::ChipLegend), self.leaf(Part::FastLegend), spacer()]).gap(2 * self.cell.w),
            self.leaf(Part::Plot).grow(1),
        ])
        .pad(GRAPH_FRAME)
        .gap(1)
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
        let mut placed = Vec::new();
        let mut note = |part: &Part, rect: Rect| placed.push((*part, rect));
        metrics.window(graph).place(inner, &mut note);
        // amiga-layout: `place` reports leaves only, so a row or column cannot be given a key
        // to learn the rectangle a frame is drawn around. The graph is therefore a leaf as
        // large as a second tree, which is placed in the rectangle that leaf was given.
        if let Some(&(_, frame)) = placed.iter().find(|(part, _)| *part == Part::Graph) {
            metrics.graph().place(frame, &mut |part: &Part, rect: Rect| placed.push((*part, rect)));
        }
        Layout(placed)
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
        let within = |rect: Rect, area: Rect| rect.x >= area.x && rect.y >= area.y && rect.right() <= area.right() && rect.bottom() <= area.bottom();
        let in_graph = |part: Part| matches!(part, Part::ChipLegend | Part::FastLegend | Part::Plot);
        for (index, &(part, rect)) in self.0.iter().enumerate() {
            let min = metrics.min(part);
            if rect.w < min.w || rect.h < min.h {
                return Some(format!("{part:?} at {rect:?} is smaller than its minimum {min:?}"));
            }
            let area = if in_graph(part) { self.rect(Part::Graph).inset(GRAPH_FRAME) } else { inner };
            if !within(rect, area) {
                return Some(format!("{part:?} at {rect:?} reaches out of {area:?}"));
            }
            for &(other, taken) in &self.0[index + 1..] {
                let apart = rect.right() < taken.x || taken.right() < rect.x || rect.bottom() < taken.y || taken.bottom() < rect.y;
                if !apart && !(part == Part::Graph && in_graph(other)) {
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
    Save,
    About,
    Quit,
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

pub const MENUS: [Entry; 11] = [
    Entry::Title(c"Project"),
    Entry::Item(c"Save snapshot as text...", Some(c"S"), Some(Command::Save)),
    Entry::Item(c"About...", Some(c"?"), Some(Command::About)),
    Entry::Bar,
    Entry::Item(c"Quit", Some(c"Q"), Some(Command::Quit)),
    Entry::Title(c"Settings"),
    Entry::Item(c"Update rate", None, None),
    Entry::Sub(c"Every second", c"1", Command::Rate(1)),
    Entry::Sub(c"Every 2 seconds", c"2", Command::Rate(2)),
    Entry::Sub(c"Every 5 seconds", c"5", Command::Rate(5)),
    Entry::Sub(c"Paused", c"0", Command::Rate(0)),
];

/// The rate checked when the program starts.
pub const DEFAULT_RATE: u8 = 2;

/// `MENUNULL`: no menu item.
pub const MENU_NULL: u16 = 0xFFFF;
const NO_SUB: u16 = 0x1F;

/// Intuition's number for each entry of [`MENUS`] that has a command:
/// menu in bits 0-4, item in bits 5-10, sub-item in bits 11-15.
fn codes() -> impl Iterator<Item = (u16, Command)> {
    let (mut menu, mut item, mut sub) = (0u16, 0u16, 0u16);
    let mut first = true;
    MENUS.iter().filter_map(move |entry| match *entry {
        Entry::Title(_) => {
            menu = if first { 0 } else { menu + 1 };
            first = false;
            item = 0;
            None
        }
        Entry::Item(_, _, command) => {
            item += 1;
            sub = 0;
            command.map(|command| (menu | (item - 1) << 5 | NO_SUB << 11, command))
        }
        Entry::Bar => {
            item += 1;
            None
        }
        Entry::Sub(_, _, command) => {
            sub += 1;
            Some((menu | (item - 1) << 5 | (sub - 1) << 11, command))
        }
    })
}

/// The command of the menu item with this number.
pub fn command(code: u16) -> Option<Command> {
    codes().find(|(candidate, _)| *candidate == code).map(|(_, command)| command)
}

/// The menu number that picks a command.
pub fn menu_code(command: Command) -> Option<u16> {
    codes().find(|(_, candidate)| *candidate == command).map(|(code, _)| code)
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
        // Width: the status line is the widest part; height: gadget row, titles, three rows,
        // the graph (legend and three rows in its frame) and the status line, with the gaps.
        assert_eq!(TOPAZ.min_inner(), Size { w: 400 + 8, h: 4 + 14 + 3 + 8 + 3 + 28 + 3 + (3 + 8 + 1 + 24 + 3) + 3 + 8 + 4 });
        assert_eq!(TOPAZ.window(false).min(), Size { w: 408, h: 4 + 14 + 3 + 8 + 3 + 28 + 3 + 8 + 4 });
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
                }
            }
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
        // The list and the graph share the height and take the width.
        assert_eq!(large.rect(Part::List), Rect { w: small.rect(Part::List).w + 100, h: small.rect(Part::List).h + 30, ..small.rect(Part::List) });
        assert_eq!(large.rect(Part::Graph).h, small.rect(Part::Graph).h + 30);
        assert_eq!(large.rect(Part::Plot).h, small.rect(Part::Plot).h + 30);
        assert_eq!(large.rect(Part::Status).y, small.rect(Part::Status).y + 60);
        assert_eq!(large.rect(Part::Status).h, 8);
        // Without the graph the list has all of it.
        assert_eq!(at(min.w, min.h + 60, false).rect(Part::List).bottom(), large.rect(Part::Graph).bottom());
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
    fn menu_numbers_match_intuitions_packing() {
        assert_eq!(menu_code(Command::Save), Some(0xF800));
        assert_eq!(menu_code(Command::About), Some(0xF800 | 1 << 5));
        // The separator bar is item 2.
        assert_eq!(menu_code(Command::Quit), Some(0xF800 | 3 << 5));
        assert_eq!(menu_code(Command::Rate(1)), Some(1));
        assert_eq!(menu_code(Command::Rate(0)), Some(1 | 3 << 11));
        assert_eq!(command(1 | 2 << 11), Some(Command::Rate(5)));
        assert_eq!(command(MENU_NULL), None);
        assert_eq!(command(0xF800 | 2 << 5), None);
        assert_eq!(command(1 | NO_SUB << 11), None);
        for (code, expected) in codes() {
            assert_eq!(command(code), Some(expected));
        }
        assert!(menu_code(Command::Rate(DEFAULT_RATE)).is_some());
    }
}
