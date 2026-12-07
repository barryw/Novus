//! Where things go in the window, computed from the fonts' sizes and the
//! window's inner area, and the menus with the commands they stand for.
//! Nothing here touches the system.

use std::ffi::CStr;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: i16,
    pub y: i16,
    pub w: i16,
    pub h: i16,
}

impl Rect {
    pub fn right(&self) -> i16 {
        self.x + self.w - 1
    }

    pub fn bottom(&self) -> i16 {
        self.y + self.h - 1
    }

    /// The rectangle `by` pixels inside this one on every side.
    pub fn inset(&self, by: i16) -> Rect {
        Rect { x: self.x + by, y: self.y + by, w: self.w - 2 * by, h: self.h - 2 * by }
    }
}

/// The sizes the layout depends on, measured from the fonts.
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    /// Height of the screen's font, which labels the gadgets.
    pub label_height: i16,
    /// Character cell of the fixed-width font the rows are shown in.
    pub cell_w: i16,
    pub cell_h: i16,
    pub baseline: i16,
    /// Width the cycle gadget needs for its longest label.
    pub cycle_w: i16,
    /// Width the button needs for its label.
    pub button_w: i16,
}

const MARGIN: i16 = 4;
const GAP: i16 = 3;
/// A list view's frame and margin around its rows.
const LIST_FRAME: i16 = 4;
/// Width of a list view's scroll bar (the GadTools default).
const LIST_SCROLLER: i16 = 16;
const MIN_COLUMNS: i16 = 40;
const MIN_ROWS: i16 = 3;
const GRAPH_ROWS: i16 = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layout {
    pub cycle: Rect,
    pub button: Rect,
    /// Left end and baseline of the column titles.
    pub header: (i16, i16),
    pub list: Rect,
    /// The history graph's frame, on the page that has one.
    pub graph: Option<Rect>,
    /// Left end and baseline of the status line.
    pub status: (i16, i16),
    /// The whole line each of the two texts may be drawn in.
    pub header_area: Rect,
    pub status_area: Rect,
}

fn gadget_height(metrics: &Metrics) -> i16 {
    metrics.label_height + 6
}

/// The smallest inner width and height in which every page fits.
pub fn min_inner(metrics: &Metrics) -> (i16, i16) {
    let top = metrics.cycle_w + GAP + metrics.button_w;
    let list = MIN_COLUMNS * metrics.cell_w + 2 * LIST_FRAME + LIST_SCROLLER;
    let height = MARGIN
        + gadget_height(metrics)
        + GAP
        + metrics.cell_h
        + 2
        + (MIN_ROWS * metrics.cell_h + LIST_FRAME)
        + GAP
        + (GRAPH_ROWS * metrics.cell_h + LIST_FRAME)
        + GAP
        + metrics.cell_h
        + MARGIN;
    (top.max(list) + 2 * MARGIN, height)
}

/// Lays the window out in `inner`, which must be at least `min_inner`.
/// With `graph`, the lower part of the list's space goes to the graph.
pub fn layout(inner: Rect, metrics: &Metrics, graph: bool) -> Layout {
    let x = inner.x + MARGIN;
    let w = inner.w - 2 * MARGIN;
    let gadget_h = gadget_height(metrics);
    let mut y = inner.y + MARGIN;
    let cycle = Rect { x, y, w: metrics.cycle_w, h: gadget_h };
    let button = Rect { x: x + w - metrics.button_w, y, w: metrics.button_w, h: gadget_h };
    y += gadget_h + GAP;
    let header_area = Rect { x, y, w, h: metrics.cell_h };
    y += metrics.cell_h + 2;
    let status_area = Rect { x, y: inner.bottom() - MARGIN - metrics.cell_h + 1, w, h: metrics.cell_h };
    let space = status_area.y - GAP - y;
    let rows_in = |height: i16| (height - LIST_FRAME) / metrics.cell_h;
    let (list_h, graph) = if graph {
        // The list keeps up to eight rows; the graph takes what is left.
        let rows = rows_in(space - GAP - (GRAPH_ROWS * metrics.cell_h + LIST_FRAME)).clamp(MIN_ROWS, 8);
        let list_h = rows * metrics.cell_h + LIST_FRAME;
        let top = y + list_h + GAP;
        (list_h, Some(Rect { x, y: top, w, h: status_area.y - GAP - top }))
    } else {
        (rows_in(space) * metrics.cell_h + LIST_FRAME, None)
    };
    Layout {
        cycle,
        button,
        header: (x + LIST_FRAME, header_area.y + metrics.baseline),
        list: Rect { x, y, w, h: list_h },
        graph,
        status: (x, status_area.y + metrics.baseline),
        header_area,
        status_area,
    }
}

/// How many characters of a row fit in the list.
pub fn list_columns(layout: &Layout, metrics: &Metrics) -> usize {
    ((layout.list.w - 2 * LIST_FRAME - LIST_SCROLLER) / metrics.cell_w).max(0) as usize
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

    const TOPAZ: Metrics = Metrics { label_height: 8, cell_w: 8, cell_h: 8, baseline: 6, cycle_w: 200, button_w: 80 };
    const BIG: Metrics = Metrics { label_height: 15, cell_w: 10, cell_h: 16, baseline: 12, cycle_w: 260, button_w: 110 };

    fn check(inner: Rect, metrics: &Metrics, graph: bool) {
        let layout = layout(inner, metrics, graph);
        let inside = |rect: Rect| {
            assert!(rect.w > 0 && rect.h > 0, "{rect:?}");
            assert!(rect.x >= inner.x && rect.y >= inner.y, "{rect:?} in {inner:?}");
            assert!(rect.right() <= inner.right() && rect.bottom() <= inner.bottom(), "{rect:?} in {inner:?}");
        };
        let mut stack = vec![layout.cycle, layout.header_area, layout.list];
        stack.extend(layout.graph);
        stack.push(layout.status_area);
        for pair in stack.windows(2) {
            assert!(pair[0].bottom() < pair[1].y, "{:?} overlaps {:?}", pair[0], pair[1]);
        }
        stack.push(layout.button);
        stack.into_iter().for_each(inside);
        assert!(layout.cycle.right() < layout.button.x);
        assert!((layout.list.h - LIST_FRAME) / metrics.cell_h >= MIN_ROWS);
        assert_eq!((layout.list.h - LIST_FRAME) % metrics.cell_h, 0);
        assert_eq!(layout.graph.is_some(), graph);
        if let Some(graph) = layout.graph {
            assert!(graph.h >= GRAPH_ROWS * metrics.cell_h + LIST_FRAME);
        }
        assert!(list_columns(&layout, metrics) >= MIN_COLUMNS as usize);
    }

    #[test]
    fn everything_fits_from_the_minimum_size_up() {
        for metrics in [TOPAZ, BIG] {
            let (min_w, min_h) = min_inner(&metrics);
            for (extra_w, extra_h) in [(0, 0), (1, 1), (37, 5), (300, 200), (900, 700)] {
                let inner = Rect { x: 4, y: 11, w: min_w + extra_w, h: min_h + extra_h };
                check(inner, &metrics, false);
                check(inner, &metrics, true);
            }
        }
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
