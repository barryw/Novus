//! Where the settings window's gadgets go: one `amiga::layout` tree, built
//! from text sizes measured in the gadgets' font. Nothing here calls the
//! system, so the tests run on the development machine.

use amiga::layout::{Node, Rect, Size, column, grid, leaf, row, space};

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
/// The lines a list has room for at least; before V39 the box that names
/// the selected line under the list takes one of them.
const LIST_LINES: i16 = 5;
/// `INTERWIDTH` and `INTERHEIGHT` of `libraries/gadtools.h`. GadTools ends a
/// label on the left `INTERWIDTH` before its gadget.
const ACROSS: i16 = 8;
const DOWN: i16 = 4;
/// Free at the window's left and right edges, and at its top and bottom.
const EDGE: Size = Size { w: 8, h: 4 };

/// The smallest size of a leaf: its text and the frame of its kind.
fn min_of(slot: Slot, m: &Measured) -> Size {
    let (text, frame) = match slot {
        Slot::Label(Control::Hotkey) => (m.hotkey_label, Size::default()),
        Slot::Label(_) => (m.action_label, Size::default()),
        Slot::Gadget(Control::List) => return Size { w: m.field + LIST.w, h: LIST_LINES * m.line + LIST.h },
        Slot::Gadget(Control::Hotkey | Control::Action) => (m.field, STRING),
        Slot::Gadget(Control::Capture) => (m.capture, BUTTON),
        Slot::Gadget(Control::Status) => (m.status, TEXT),
        Slot::Gadget(button) => (BUTTONS.iter().position(|&known| known == button).map_or(0, |index| m.buttons[index]), BUTTON),
    };
    Size { w: text + frame.w, h: m.line + frame.h }
}

/// The window's contents. The list takes all spare width and, in whole
/// lines, all spare height; labels and fields are a grid, so the labels are
/// one column as wide as the wider; the five buttons are equally wide.
pub fn tree(m: &Measured) -> Node<Slot> {
    let part = |slot| leaf(slot, min_of(slot, m));
    let gadget = |control| part(Slot::Gadget(control));
    // amiga::layout: a grid has one gap for both directions, and GadTools
    // ends a label INTERWIDTH before its gadget, so each label carries the
    // difference as space after it.
    let label = |control| row([part(Slot::Label(control)).grow(1), space(Size { w: ACROSS - DOWN, h: 0 })]);
    column([
        gadget(Control::List).grow(1).step(Size { w: 1, h: m.line }),
        grid(2, [
            label(Control::Hotkey),
            row([gadget(Control::Hotkey).grow(1), gadget(Control::Capture)]).gap(ACROSS).grow(1),
            label(Control::Action),
            gadget(Control::Action),
        ])
        .gap(DOWN),
        row(BUTTONS.map(gadget)).equal().gap(ACROSS),
        gadget(Control::Status),
    ])
    .gap(DOWN)
    .pad_by(EDGE.w, EDGE.h)
}

/// The smallest inner area of the window.
pub fn min(m: &Measured) -> Size {
    tree(m).min()
}

/// The inner area the window opens with: room for four more lines.
pub fn opening(m: &Measured) -> Size {
    let min = min(m);
    Size { w: min.w, h: min.h + 4 * m.line }
}

/// The rectangle of one leaf among those placed.
pub fn rect_of(rects: &[(Slot, Rect)], slot: Slot) -> Option<Rect> {
    rects.iter().find(|(known, _)| *known == slot).map(|&(_, rect)| rect)
}

/// Places the tree and checks the result: every leaf there, inside `area`,
/// no smaller than its minimum, and no two of them overlapping.
pub fn verify(m: &Measured, area: Rect) -> Result<Vec<(Slot, Rect)>, String> {
    let tree = tree(m);
    let (rects, mut least) = (tree.rects(area), Vec::new());
    tree.leaves(&mut |_, min| least.push(min));
    if rects.len() != CONTROLS.len() + 2 {
        return Err(format!("{} leaves placed", rects.len()));
    }
    for (index, (&(slot, rect), least)) in rects.iter().zip(least).enumerate() {
        if !area.contains(&rect) {
            return Err(format!("{slot:?} at {rect:?} is not inside {area:?}"));
        }
        if rect.w < least.w || rect.h < least.h {
            return Err(format!("{slot:?} at {rect:?} is smaller than {least:?}"));
        }
        if let Some((other, taken)) = rects[..index].iter().find(|(_, taken)| rect.intersects(taken)) {
            return Err(format!("{slot:?} at {rect:?} overlaps {other:?} at {taken:?}"));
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
            assert_eq!(gadget(&rects, Control::List).h, 5 * m.line + 4);
        }
        assert_eq!(min(&small), Size { w: 56 * 8 + 12 + 16, h: 44 + 4 * 14 + 4 * 4 + 8 });
        assert!(min(&large).w > min(&small).w && min(&large).h > min(&small).h);
    }

    #[test]
    fn less_than_the_minimum_does_not_fit() {
        // The leaves keep their sizes and the padding, so they leave an
        // area that is smaller by more than the padding at the far edge.
        let m = measured(8, 8);
        let least = min(&m);
        assert!(verify(&m, Rect { x: 0, y: 0, w: least.w - EDGE.w, h: least.h - EDGE.h }).is_ok());
        assert!(verify(&m, Rect { x: 0, y: 0, w: least.w - EDGE.w - 1, h: least.h }).is_err());
        assert!(verify(&m, Rect { x: 0, y: 0, w: least.w, h: least.h - EDGE.h - 1 }).is_err());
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
        assert_eq!((buttons[0].x, buttons[4].right()), (4 + EDGE.w, 4 + size.w - EDGE.w - 1));
        let widths = buttons.map(|button| button.w);
        // Five share what four gaps leave; a remainder goes to the last ones.
        assert_eq!(widths.iter().sum::<i16>(), size.w - 2 * EDGE.w - 4 * ACROSS);
        assert!(widths.iter().all(|&width| width - widths[0] <= 1 && width >= widths[0]));
        assert!(buttons.windows(2).all(|pair| pair[1].x == pair[0].right() + 1 + ACROSS && pair[1].y == pair[0].y));
    }

    #[test]
    fn the_list_takes_all_spare_room() {
        let m = measured(8, 8);
        let least = min(&m);
        let (small, large) = (at(&m, least), at(&m, Size { w: least.w + 70, h: least.h + 48 }));
        let grown = |large: &[(Slot, Rect)], control| {
            let (before, after) = (gadget(&small, control), gadget(large, control));
            (after.w - before.w, after.h - before.h, after.y - before.y)
        };
        assert_eq!(grown(&large, Control::List), (70, 48, 0));
        // What is below the list moves down and widens, and keeps its height.
        assert_eq!(grown(&large, Control::Hotkey), (70, 0, 48));
        assert_eq!(grown(&large, Control::Capture), (0, 0, 48));
        assert_eq!(grown(&large, Control::Action), (70, 0, 48));
        assert_eq!(grown(&large, Control::Status), (70, 0, 48));
        assert_eq!(gadget(&large, Control::Status).bottom(), 11 + least.h + 48 - EDGE.h - 1);
        // The list grows by whole lines; what is less than a line stays free at the bottom.
        let odd = at(&m, Size { w: least.w, h: least.h + 45 });
        assert_eq!((grown(&odd, Control::List), grown(&odd, Control::Status)), ((0, 40, 0), (0, 0, 40)));
    }
}
