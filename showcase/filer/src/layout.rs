//! The commands of the program and the layout of its windows: one tree of
//! rows and columns for each, with every leaf as large as its text measures
//! in the font it is drawn with. `amiga::layout` turns a tree and a window's
//! inner area into the gadgets' rectangles.

use crate::text::STATUS_WIDEST;
use amiga::layout::{Node, Rect, Size, column, leaf, row, spacer};

/// What a button, menu item or key asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Copy,
    Move,
    Rename,
    Delete,
    MakeDir,
    Protect,
    Comment,
    Info,
    Parent,
    Root,
    Select,
    Refresh,
    All,
    Clear,
    Choose,
    OtherPane,
    About,
    Quit,
    /// Shows or hides `.info` files in the lists.
    Icons,
    /// Saves the settings in the program's icon.
    Save,
}

impl Command {
    pub const ALL: [Command; 20] = {
        use Command::*;
        [Copy, Move, Rename, Delete, MakeDir, Protect, Comment, Info, Parent, Root, Select, Refresh, All, Clear, Choose, OtherPane, About, Quit, Icons, Save]
    };

    /// The number a menu item carries for the command; 0 is no command.
    pub const fn code(self) -> u32 {
        self as u32 + 1
    }

    pub fn from_code(code: u32) -> Option<Command> {
        Command::ALL.into_iter().find(|command| command.code() == code)
    }
}

/// The button bank: command, label (`_` marks the key) and key.
pub const BUTTONS: [(Command, &str, u8); 12] = [
    (Command::Copy, "_Copy", b'c'),
    (Command::Move, "_Move", b'm'),
    (Command::Rename, "Re_name", b'n'),
    (Command::Delete, "_Delete", b'd'),
    (Command::MakeDir, "Ma_keDir", b'k'),
    (Command::Protect, "_Protect", b'p'),
    (Command::Comment, "C_omment", b'o'),
    (Command::Info, "_Info", b'i'),
    (Command::Parent, "P_arent", b'a'),
    (Command::Root, "_Root", b'r'),
    (Command::Select, "_Select", b's'),
    (Command::Refresh, "Re_fresh", b'f'),
];

/// The command a plain key stands for: a button's letter, Tab for the other
/// pane, Del to delete, `/` for the parent, `+` and `-` to select all or
/// none, `.` to show or hide the `.info` files.
pub fn for_key(key: u8) -> Option<Command> {
    match key {
        b'\t' => Some(Command::OtherPane),
        0x7F => Some(Command::Delete),
        b'/' => Some(Command::Parent),
        b'+' => Some(Command::All),
        b'-' => Some(Command::Clear),
        b'.' => Some(Command::Icons),
        _ => BUTTONS.iter().find(|button| button.2 == key.to_ascii_lowercase()).map(|button| button.0),
    }
}

/// Gadget identifiers of the main window.
pub const ID_PATH: u16 = 1;
pub const ID_LIST: u16 = 3;
pub const ID_STATUS: u16 = 5;
pub const ID_DETAIL: u16 = 7;
pub const ID_VOLUME: u16 = 20;
pub const ID_BUTTON: u16 = 40;
/// Gadget identifiers of the requester windows.
pub const ID_FIELD: u16 = 1;
pub const ID_OK: u16 = 2;
pub const ID_CANCEL: u16 = 3;
pub const ID_LINE: u16 = 10;
/// The most volume buttons shown. A volume's name is cut to the width of
/// its button, which is at least that of `VOLUME_LEAST`.
pub const MAX_VOLUMES: usize = 8;
const VOLUME_LEAST: &str = "nnnnn";
/// Shown in the detail line when a volume comes or goes.
pub const VOLUMES_CHANGED: &str = "Volumes changed: start Filer again for their buttons.";

/// The fonts of the window, as the layout needs them.
pub trait Measure {
    /// How many pixels wide `text` is in the font of the buttons, text
    /// lines and string gadgets.
    fn width(&self, text: &str) -> i16;
    /// The height of that font.
    fn height(&self) -> i16;
    /// One character of the fixed-width font of the lists.
    fn cell(&self) -> Size;
}

/// What GadTools puts around the text of a button, text line, string gadget
/// or list: the bevel and the space inside it. A text line shows a text
/// whole if it is no wider than the line less these 8 pixels, and drops the
/// characters that do not fit otherwise (seen on V37 and V47 by reading the
/// window's pixels).
const FRAME: Size = Size { w: 8, h: 4 };
/// The width of a list's scroll bar (the default of `GTLV_ScrollWidth`).
const SCROLLER: i16 = 16;
const GAP: i16 = 2;
const MARGIN: i16 = 4;
/// A list row is a mark, the name, and 17 columns of size and date.
const ROW_COLUMNS: i16 = 18;
const NAME_COLUMNS: (i16, i16) = (8, 30);

/// The smallest button that shows `label` (a `_` marks its key and is not drawn).
pub fn button(m: &dyn Measure, label: &str) -> Size {
    line(m, &label.replace('_', ""))
}

/// The smallest text line or string gadget that shows `text` whole.
pub fn line(m: &dyn Measure, text: &str) -> Size {
    Size { w: m.width(text).saturating_add(FRAME.w), h: m.height() + FRAME.h }
}

/// The smallest list with this many columns and rows.
fn list(m: &dyn Measure, columns: i16, rows: i16) -> Size {
    Size { w: columns * m.cell().w + FRAME.w + SCROLLER, h: rows * m.cell().h + FRAME.h }
}

/// The pixels a text line or button of this rectangle has for its text.
pub fn room(rect: Rect) -> i16 {
    rect.w - FRAME.w
}

/// The characters of an entry's name a list of this rectangle shows:
/// protection bits and comment follow if room is left.
pub fn name_width(list: Rect, cell: Size) -> usize {
    ((list.w - FRAME.w - SCROLLER) / cell.w.max(1) - ROW_COLUMNS).clamp(NAME_COLUMNS.0, NAME_COLUMNS.1) as usize
}

/// An equal-width bank of buttons, with empty places up to `places`.
fn bank<'l>(m: &dyn Measure, first: u16, labels: impl Iterator<Item = &'l str>, places: usize) -> Node<u16> {
    let mut buttons: Vec<Node<u16>> = labels.enumerate().map(|(index, label)| leaf(first + index as u16, button(m, label))).collect();
    buttons.resize_with(places.max(buttons.len()), spacer);
    row(buttons).equal().gap(GAP)
}

/// The main window: two panes side by side that share the width equally and
/// take all the height that is left, each a path field, a list and a status
/// line; below them the detail line, the volume buttons and two rows of
/// command buttons.
pub fn main(m: &dyn Measure, volumes: usize) -> Node<u16> {
    let pane = |pane: u16| {
        column([
            leaf(ID_PATH + pane, line(m, "")),
            // A GadTools list is a whole number of rows high, so it grows
            // by rows: the status line sits right under the last one.
            leaf(ID_LIST + pane, list(m, NAME_COLUMNS.0 + ROW_COLUMNS, 3)).grow(1).step(Size { w: 1, h: m.cell().h }),
            leaf(ID_STATUS + pane, line(m, STATUS_WIDEST)),
        ])
        .gap(GAP)
    };
    let mut rows = vec![row([pane(0), pane(1)]).equal().gap(GAP).grow(1), leaf(ID_DETAIL, line(m, VOLUMES_CHANGED))];
    if volumes > 0 {
        rows.push(bank(m, ID_VOLUME, [VOLUME_LEAST].into_iter().cycle().take(volumes.min(MAX_VOLUMES)), MAX_VOLUMES));
    }
    // Two equal rows, not a grid: a grid lines the columns up but makes each
    // only as wide as its own widest label, and a bank wants all twelve
    // buttons the same width. Equal rows of as many places line up too.
    let half = BUTTONS.len() / 2;
    for (index, labels) in BUTTONS.chunks(half).enumerate() {
        rows.push(bank(m, ID_BUTTON + (index * half) as u16, labels.iter().map(|button| button.1), half));
    }
    column(rows).pad(MARGIN).gap(GAP)
}

/// Three equal places: gadgets in the outer two, or one in the middle.
fn thirds(m: &dyn Measure, left: Option<(u16, &str)>, middle: Option<(u16, &str)>, right: Option<(u16, &str)>) -> Node<u16> {
    row([left, middle, right].map(|place| place.map_or_else(spacer, |(id, label)| leaf(id, button(m, label))))).equal()
}

/// The requester that asks for a line of text: a string gadget of 40
/// characters above OK and Cancel.
pub fn ask(m: &dyn Measure) -> Node<u16> {
    column([leaf(ID_FIELD, line(m, &"n".repeat(40))), thirds(m, Some((ID_OK, "_OK")), None, Some((ID_CANCEL, "_Cancel")))]).pad(MARGIN).gap(2 * GAP)
}

/// The progress window: a line of 44 characters above Cancel.
pub fn progress(m: &dyn Measure) -> Node<u16> {
    column([leaf(ID_FIELD, line(m, &"n".repeat(44))), thirds(m, None, Some((ID_CANCEL, "_Cancel")), None)]).pad(MARGIN).gap(2 * GAP)
}

/// The Info window: `lines` lines of text, the list of tool types, and OK.
pub fn info(m: &dyn Measure, lines: u16) -> Node<u16> {
    let texts = (0..lines).map(|index| leaf(ID_LINE + index, line(m, &"n".repeat(50))));
    column(texts.chain([leaf(ID_FIELD, list(m, 40, 5)), thirds(m, None, Some((ID_OK, "_OK")), None)])).pad(MARGIN).gap(GAP)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A proportional font: `per` pixels a character, and 3 more for a capital.
    struct Font {
        per: i16,
        height: i16,
    }

    impl Measure for Font {
        fn width(&self, text: &str) -> i16 {
            text.chars().map(|c| self.per + if c.is_uppercase() { 3 } else { 0 }).sum()
        }

        fn height(&self) -> i16 {
            self.height
        }

        fn cell(&self) -> Size {
            Size { w: self.per + 1, h: self.height - 1 }
        }
    }

    const TOPAZ: Font = Font { per: 8, height: 8 };
    const LARGE: Font = Font { per: 11, height: 15 };

    fn at(rects: &[(u16, Rect)], id: u16) -> Rect {
        rects.iter().find(|rect| rect.0 == id).expect("the gadget has a leaf").1
    }

    /// The tree placed in `area`: every leaf inside it, no two
    /// overlapping, none below its minimum.
    fn sound(tree: &Node<u16>, area: Rect) -> Vec<(u16, Rect)> {
        let rects = tree.rects(area);
        tree.leaves(&mut |&id, min| assert!(at(&rects, id).w >= min.w && at(&rects, id).h >= min.h, "{id}: {:?} smaller than {min:?}", at(&rects, id)));
        for (index, &(id, rect)) in rects.iter().enumerate() {
            assert!(area.contains(&rect), "{id}: {rect:?} outside {area:?}");
            for &(other, b) in &rects[index + 1..] {
                assert!(!rect.intersects(&b), "{id} {rect:?} overlaps {other} {b:?}");
            }
        }
        rects
    }

    #[test]
    fn main_window_at_its_minimum() {
        for (font, count) in [(TOPAZ, 5), (LARGE, 8), (TOPAZ, 0), (LARGE, 10)] {
            let tree = main(&font, count);
            let min = tree.min();
            let rects = sound(&tree, Rect { x: 4, y: 11, w: min.w, h: min.h });
            assert_eq!(rects.len(), 7 + count.min(MAX_VOLUMES) + BUTTONS.len());
            // Measured, not assumed: the widest status line and every label fit.
            assert!(room(at(&rects, ID_STATUS)) >= font.width(STATUS_WIDEST) && room(at(&rects, ID_DETAIL)) >= font.width(VOLUMES_CHANGED));
            for (index, entry) in BUTTONS.iter().enumerate() {
                assert!(room(at(&rects, ID_BUTTON + index as u16)) >= font.width(&entry.1.replace('_', "")), "{}", entry.1);
            }
            assert!(at(&rects, ID_PATH).h >= font.height + 4 && at(&rects, ID_LIST).h >= 3 * font.cell().h + 4);
        }
        // With the ROM fonts of 8 and 9 pixels (10 wide) the window fits a
        // 640-pixel screen.
        assert!(main(&TOPAZ, 8).min().w + 8 <= 640 && main(&Font { per: 10, height: 9 }, 8).min().w + 8 <= 640);
    }

    #[test]
    fn main_window_grows_into_its_panes() {
        let tree = main(&TOPAZ, 3);
        let min = tree.min();
        let small = tree.rects(Rect { x: 0, y: 0, w: min.w, h: min.h });
        let area = Rect { x: 4, y: 11, w: min.w + 101, h: min.h + 57 };
        let rects = sound(&tree, area);
        let [left, right] = [0, 1].map(|pane| [ID_PATH, ID_LIST, ID_STATUS].map(|id| at(&rects, id + pane)));
        // The lists take the new height in whole rows of 7, 8 of them;
        // nothing else grows taller, and the pixel left over is below the
        // status lines.
        assert_eq!((left[1].h, at(&rects, ID_DETAIL).y), (at(&small, ID_LIST).h + 56, left[2].bottom() + 1 + 1 + GAP));
        assert!(rects.iter().all(|&(id, rect)| id == ID_LIST || id == ID_LIST + 1 || rect.h == at(&small, id).h));
        // The panes share the width; path and status line follow their list.
        assert_eq!((left[1].x, right[1].right()), (area.x + MARGIN, area.right() - MARGIN));
        assert!((left[1].w - right[1].w).abs() <= 1 && right[1].x == left[1].right() + 1 + GAP);
        for pane in [left, right] {
            assert!(pane.iter().all(|rect| (rect.x, rect.w) == (pane[1].x, pane[1].w)));
            assert_eq!((pane[1].y, pane[2].y), (pane[0].bottom() + 1 + GAP, pane[1].bottom() + 1 + GAP));
        }
        assert_eq!(at(&rects, ID_DETAIL).w, area.w - 2 * MARGIN);
        // Banks: equal widths from edge to edge, the two command rows in
        // the same columns, the volume buttons in the first of eight places.
        let half = BUTTONS.len() as u16 / 2;
        for index in 0..half {
            let (upper, lower) = (at(&rects, ID_BUTTON + index), at(&rects, ID_BUTTON + half + index));
            assert_eq!((upper.x, upper.w), (lower.x, lower.w));
            assert!((upper.w - at(&rects, ID_BUTTON).w).abs() <= 1 && lower.y == upper.bottom() + 1 + GAP);
        }
        assert_eq!((at(&rects, ID_BUTTON).x, at(&rects, ID_BUTTON + half - 1).right()), (area.x + MARGIN, area.right() - MARGIN));
        let volume = at(&rects, ID_VOLUME + 2);
        assert!((volume.w - (area.w - 2 * MARGIN - 7 * GAP) / 8).abs() <= 1 && volume.right() < area.x + area.w / 2);
        assert_eq!(at(&rects, ID_BUTTON + half).bottom(), area.bottom() - MARGIN);
    }

    #[test]
    fn requesters() {
        for font in [TOPAZ, LARGE] {
            for (tree, leaves) in [(ask(&font), 3), (progress(&font), 2), (info(&font, 5), 7)] {
                let min = tree.min();
                let rects = sound(&tree, Rect { x: 4, y: 11, w: min.w, h: min.h });
                assert_eq!(rects.len(), leaves);
                assert!(room(at(&rects, ID_FIELD)) >= font.width(&"n".repeat(40)));
            }
            let rects = ask(&font).rects(Rect { x: 0, y: 0, w: ask(&font).min().w, h: 100 });
            let (ok, cancel) = (at(&rects, ID_OK), at(&rects, ID_CANCEL));
            assert!((ok.w - cancel.w).abs() <= 1);
            assert!(room(cancel) >= font.width("Cancel") && ok.x == MARGIN && cancel.right() == ask(&font).min().w - MARGIN - 1);
        }
    }

    #[test]
    fn list_rows() {
        let cell = Size { w: 8, h: 8 };
        assert_eq!(name_width(Rect { x: 0, y: 0, w: 304, h: 40 }, cell), 17);
        assert_eq!(name_width(Rect { x: 0, y: 0, w: 100, h: 40 }, cell), 8);
        assert_eq!(name_width(Rect { x: 0, y: 0, w: 2000, h: 40 }, cell), 30);
        assert_eq!(name_width(Rect { x: 0, y: 0, w: 10, h: 40 }, Size::default()), 8);
    }

    #[test]
    fn keys() {
        assert_eq!(for_key(b'C'), Some(Command::Copy));
        assert_eq!(for_key(b'\t'), Some(Command::OtherPane));
        assert_eq!(for_key(b'x'), None);
        assert_eq!(for_key(b'.'), Some(Command::Icons));
        assert!(Command::ALL.into_iter().all(|command| Command::from_code(command.code()) == Some(command)));
        assert_eq!(Command::from_code(0), None);
        let mut keys: Vec<u8> = BUTTONS.iter().map(|b| b.2).collect();
        keys.dedup();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), BUTTONS.len());
        assert!(BUTTONS.iter().all(|b| b.1.to_ascii_lowercase().contains(&format!("_{}", b.2 as char))));
    }
}
