//! Where the settings window's gadgets go: one `amiga-layout` tree, built
//! from text sizes measured in the gadgets' font. Nothing here calls the
//! system, so the tests run on the development machine.

use amiga_layout::{Node, Rect, Size, column, leaf, row};

/// The gadgets, by the number GadTools reports them with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum Control {
    List = 1,
    Hotkey,
    Capture,
    Action,
    Add,
    Remove,
    Test,
    Save,
    Help,
    Status,
}

pub const CONTROLS: [Control; 10] =
    [Control::List, Control::Hotkey, Control::Capture, Control::Action, Control::Add, Control::Remove, Control::Test, Control::Save, Control::Help, Control::Status];

/// The bank of buttons, left to right.
pub const BUTTONS: [Control; 5] = [Control::Add, Control::Remove, Control::Test, Control::Save, Control::Help];

/// A leaf of the tree: a gadget, or the label GadTools writes to the left of
/// a string gadget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Gadget(Control),
    Label(Control),
}

/// What was measured in the gadgets' font: its height and the pixel widths
/// of the texts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Measured {
    pub line: i16,
    pub hotkey_label: i16,
    pub action_label: i16,
    pub capture: i16,
    /// The labels of [`BUTTONS`].
    pub buttons: [i16; 5],
    /// The text a string gadget and a line of the list show at least.
    pub field: i16,
    /// The longest of the status line's fixed messages.
    pub status: i16,
}

/// What each GadTools kind needs around its text: the bevel and the room
/// inside it. These are the kinds' frames, not a font's size.
const BUTTON: Size = Size { w: 16, h: 6 };
const STRING: Size = Size { w: 12, h: 6 };
/// A bordered text display.
pub const TEXT: Size = Size { w: 12, h: 6 };
/// A list: its frame and a scroller of the default width, 16.
const LIST: Size = Size { w: 28, h: 4 };
/// The lines a list shows at least. One more is kept for the box that names
/// the selected line under the list before V39.
const LIST_LINES: i16 = 4;
/// `INTERWIDTH` and `INTERHEIGHT` of `libraries/gadtools.h`. GadTools ends a
/// label on the left `INTERWIDTH` before its gadget.
const ACROSS: i16 = 8;
const DOWN: i16 = 4;
const EDGE: i16 = 4;

/// The smallest size of a leaf.
pub fn min_of(slot: Slot, m: &Measured) -> Size {
    let (text, frame) = match slot {
        Slot::Label(Control::Hotkey) => (m.hotkey_label, Size { w: 0, h: STRING.h }),
        Slot::Label(_) => (m.action_label, Size { w: 0, h: STRING.h }),
        Slot::Gadget(Control::List) => return Size { w: m.field + LIST.w, h: (LIST_LINES + 1) * (m.line + 1) + LIST.h },
        Slot::Gadget(Control::Hotkey | Control::Action) => (m.field, STRING),
        Slot::Gadget(Control::Capture) => (m.capture, BUTTON),
        Slot::Gadget(Control::Status) => (m.status, TEXT),
        Slot::Gadget(button) => (BUTTONS.iter().position(|&known| known == button).map_or(0, |index| m.buttons[index]), BUTTON),
    };
    Size { w: text + frame.w, h: m.line + frame.h }
}

/// The window's contents. The list takes all spare height and width; the
/// two labels are one column, as wide as the wider; the five buttons are
/// equally wide.
pub fn tree(m: &Measured) -> Node<Slot> {
    let part = |slot| leaf(slot, min_of(slot, m));
    let gadget = |control| part(Slot::Gadget(control));
    column([
        gadget(Control::List).grow(1),
        row([
            // amiga-layout: there is no grid. The labels line up with their
            // gadgets only because every leaf of these two columns is given
            // the same height above (line + STRING.h == line + BUTTON.h) and
            // both columns the same gap.
            column([part(Slot::Label(Control::Hotkey)), part(Slot::Label(Control::Action))]).gap(DOWN),
            column([row([gadget(Control::Hotkey).grow(1), gadget(Control::Capture)]).gap(ACROSS), gadget(Control::Action)]).gap(DOWN).grow(1),
        ])
        .gap(ACROSS),
        row(BUTTONS.map(gadget)).equal().gap(ACROSS),
        gadget(Control::Status),
    ])
    .gap(DOWN)
    // amiga-layout: `pad` is the same on all four sides; the window had 8
    // pixels left and right and 4 above and below.
    .pad(EDGE)
}

/// The smallest inner area of the window.
pub fn min(m: &Measured) -> Size {
    tree(m).min()
}

/// The inner area the window opens with: room for four more lines.
pub fn opening(m: &Measured) -> Size {
    let min = min(m);
    Size { w: min.w, h: min.h + 4 * (m.line + 1) }
}

/// The rectangle of every leaf with the tree placed in `area`.
pub fn placed(m: &Measured, area: Rect) -> Vec<(Slot, Rect)> {
    let mut rects = Vec::new();
    tree(m).place(area, &mut |&slot, rect| rects.push((slot, rect)));
    rects
}

/// The rectangle of one leaf among those placed.
pub fn rect_of(rects: &[(Slot, Rect)], slot: Slot) -> Option<Rect> {
    rects.iter().find(|(known, _)| *known == slot).map(|&(_, rect)| rect)
}

pub fn inside(inner: Rect, outer: Rect) -> bool {
    inner.x >= outer.x && inner.y >= outer.y && inner.right() <= outer.right() && inner.bottom() <= outer.bottom()
}

/// Places the tree and checks the result: every leaf there, inside `area`,
/// no smaller than its minimum, and no two of them overlapping.
pub fn verify(m: &Measured, area: Rect) -> Result<Vec<(Slot, Rect)>, String> {
    let (least, rects) = (min(m), placed(m, area));
    // An area that is too low costs the bottom edge its padding before a
    // leaf leaves the area, so the leaves alone do not show it.
    if area.w < least.w || area.h < least.h {
        return Err(format!("{area:?} is smaller than the minimum, {least:?}"));
    }
    if rects.len() != CONTROLS.len() + 2 {
        return Err(format!("{} leaves placed", rects.len()));
    }
    for (index, &(slot, rect)) in rects.iter().enumerate() {
        let least = min_of(slot, m);
        if !inside(rect, area) {
            return Err(format!("{slot:?} at {rect:?} is not inside {area:?}"));
        }
        if rect.w < least.w || rect.h < least.h {
            return Err(format!("{slot:?} at {rect:?} is smaller than {least:?}"));
        }
        for &(other, taken) in &rects[..index] {
            if rect.x <= taken.right() && taken.x <= rect.right() && rect.y <= taken.bottom() && taken.y <= rect.bottom() {
                return Err(format!("{slot:?} at {rect:?} overlaps {other:?} at {taken:?}"));
            }
        }
    }
    Ok(rects)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The English texts in an 8 by 8 font, and in a wider, taller one.
    fn measured(across: i16, line: i16) -> Measured {
        let width = |text: &str| text.len() as i16 * across;
        Measured {
            line,
            hotkey_label: width("Hotkey"),
            action_label: width("Action to run"),
            capture: width("Capture"),
            buttons: ["Add", "Remove", "Test", "Save", "Help"].map(width),
            field: width("ctrl alt shift f10"),
            status: width("No help: hotkeys.guide or amigaguide.library is missing."),
        }
    }

    fn at(m: &Measured, size: Size) -> Vec<(Slot, Rect)> {
        verify(m, Rect { x: 4, y: 11, w: size.w, h: size.h }).unwrap()
    }

    fn gadget(rects: &[(Slot, Rect)], control: Control) -> Rect {
        rect_of(rects, Slot::Gadget(control)).unwrap()
    }

    #[test]
    fn the_minimum_holds_every_leaf_in_any_font() {
        let (small, large) = (measured(8, 8), measured(11, 15));
        for m in [small, large] {
            let rects = at(&m, min(&m));
            // At the minimum the status line, the widest thing, is exactly its text and frame.
            assert_eq!(gadget(&rects, Control::Status).w, m.status + TEXT.w);
            assert_eq!(gadget(&rects, Control::List).h, 5 * (m.line + 1) + 4);
        }
        assert_eq!(min(&small), Size { w: 56 * 8 + 12 + 8, h: 49 + 4 * 14 + 4 * 4 + 8 });
        assert!(min(&large).w > min(&small).w && min(&large).h > min(&small).h);
    }

    #[test]
    fn one_pixel_less_than_the_minimum_does_not_fit() {
        let m = measured(8, 8);
        let least = min(&m);
        assert!(verify(&m, Rect { x: 0, y: 0, w: least.w - 1, h: least.h }).is_err());
        assert!(verify(&m, Rect { x: 0, y: 0, w: least.w, h: least.h - 1 }).is_err());
    }

    #[test]
    fn the_labels_are_one_column_as_wide_as_the_wider() {
        let m = measured(8, 8);
        let rects = at(&m, opening(&m));
        let (hotkey, action) = (rect_of(&rects, Slot::Label(Control::Hotkey)).unwrap(), rect_of(&rects, Slot::Label(Control::Action)).unwrap());
        assert_eq!((hotkey.x, hotkey.w), (action.x, action.w));
        assert_eq!(hotkey.w, m.action_label);
        // Each label ends INTERWIDTH before its gadget, on the gadget's line.
        for (label, control) in [(hotkey, Control::Hotkey), (action, Control::Action)] {
            let field = gadget(&rects, control);
            assert_eq!((label.right() + 1 + ACROSS, label.y, label.h), (field.x, field.y, field.h));
        }
        // Capture is beside the hotkey, and the action reaches as far as Capture does.
        let (capture, field) = (gadget(&rects, Control::Capture), gadget(&rects, Control::Hotkey));
        assert_eq!((capture.x, capture.y, capture.w), (field.right() + 1 + ACROSS, field.y, m.capture + BUTTON.w));
        assert_eq!(gadget(&rects, Control::Action).right(), capture.right());
    }

    #[test]
    fn the_buttons_are_equal_and_fill_the_row() {
        let m = measured(8, 8);
        let size = Size { w: min(&m).w + 33, h: min(&m).h };
        let rects = at(&m, size);
        let buttons = BUTTONS.map(|button| gadget(&rects, button));
        assert_eq!((buttons[0].x, buttons[4].right()), (4 + EDGE, 4 + size.w - EDGE - 1));
        let widths = buttons.map(|button| button.w);
        // Five share what four gaps leave; a remainder goes to the last ones.
        assert_eq!(widths.iter().sum::<i16>(), size.w - 2 * EDGE - 4 * ACROSS);
        assert!(widths.iter().all(|&width| width - widths[0] <= 1 && width >= widths[0]));
        assert!(buttons.windows(2).all(|pair| pair[1].x == pair[0].right() + 1 + ACROSS && pair[1].y == pair[0].y));
    }

    #[test]
    fn the_list_takes_all_spare_room() {
        let m = measured(8, 8);
        let least = min(&m);
        let (small, large) = (at(&m, least), at(&m, Size { w: least.w + 70, h: least.h + 45 }));
        let grown = |control| {
            let (before, after) = (gadget(&small, control), gadget(&large, control));
            (after.w - before.w, after.h - before.h, after.y - before.y)
        };
        assert_eq!(grown(Control::List), (70, 45, 0));
        // What is below the list moves down and widens, and keeps its height.
        assert_eq!(grown(Control::Hotkey), (70, 0, 45));
        assert_eq!(grown(Control::Capture), (0, 0, 45));
        assert_eq!(grown(Control::Action), (70, 0, 45));
        assert_eq!(grown(Control::Status), (70, 0, 45));
        assert_eq!(gadget(&large, Control::Status).bottom(), 11 + least.h + 45 - EDGE - 1);
    }
}
