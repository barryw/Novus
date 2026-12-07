//! The commands of the program and where the main window's gadgets go.
//! Sizes follow the screen; everything is laid out for the 8-pixel ROM font.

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
/// pane, Del to delete, `/` for the parent, `+` and `-` to select all or none.
pub fn for_key(key: u8) -> Option<Command> {
    match key {
        b'\t' => Some(Command::OtherPane),
        0x7F => Some(Command::Delete),
        b'/' => Some(Command::Parent),
        b'+' => Some(Command::All),
        b'-' => Some(Command::Clear),
        _ => BUTTONS.iter().find(|button| button.2 == key.to_ascii_lowercase()).map(|button| button.0),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i16,
    pub y: i16,
    pub w: i16,
    pub h: i16,
}

/// Gadget identifiers of the main window.
pub const ID_PATH: u16 = 1;
pub const ID_LIST: u16 = 3;
pub const ID_STATUS: u16 = 5;
pub const ID_DETAIL: u16 = 7;
pub const ID_VOLUME: u16 = 20;
pub const ID_BUTTON: u16 = 40;
/// The most volume buttons shown.
pub const MAX_VOLUMES: usize = 8;

const FONT: i16 = 8;
const GADGET: i16 = FONT + 4;
const GAP: i16 = 2;
const MARGIN: i16 = 4;
const STEP: i16 = GADGET + GAP;

/// Positions inside the window's borders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub width: i16,
    pub height: i16,
    pub path: [Rect; 2],
    pub list: [Rect; 2],
    pub status: [Rect; 2],
    pub detail: Rect,
    pub volumes: Vec<Rect>,
    pub buttons: Vec<Rect>,
    /// Characters of an entry's name a list row shows.
    pub name_width: usize,
}

/// `count` gadgets side by side across `width` at row `y`.
fn row(count: usize, slots: usize, width: i16, y: i16) -> Vec<Rect> {
    let each = (width - 2 * MARGIN + GAP) / slots as i16;
    (0..count as i16).map(|i| Rect { x: MARGIN + i * each, y, w: each - GAP, h: GADGET }).collect()
}

/// Lays the main window out for a screen of this size, with `volumes`
/// volume buttons.
pub fn layout(screen_width: i16, screen_height: i16, volumes: usize) -> Layout {
    let width = (screen_width - 12).clamp(300, 1000);
    // Path, status, detail, volume and two button rows, and the margins.
    let fixed = 2 * MARGIN + 6 * STEP + GAP;
    // Leave the screen's title bar and the window's own borders free.
    let rows = ((screen_height - 26 - fixed - 4) / FONT).clamp(3, 40);
    let list_height = rows * FONT + 4;
    let pane = (width - 2 * MARGIN - GAP) / 2;
    let x = [MARGIN, MARGIN + pane + GAP];
    let list_y = MARGIN + STEP;
    let status_y = list_y + list_height + GAP;
    let both = |y: i16, h: i16| [0, 1].map(|i| Rect { x: x[i], y, w: pane, h });
    let half = BUTTONS.len() / 2;
    let mut buttons = row(half, half, width, status_y + 3 * STEP);
    buttons.extend(row(BUTTONS.len() - half, half, width, status_y + 4 * STEP));
    Layout {
        width,
        height: status_y + 5 * STEP - GAP + MARGIN,
        path: both(MARGIN, GADGET),
        list: both(list_y, list_height),
        status: both(status_y, GADGET),
        detail: Rect { x: MARGIN, y: status_y + STEP, w: width - 2 * MARGIN, h: GADGET },
        volumes: row(volumes.min(MAX_VOLUMES), MAX_VOLUMES, width, status_y + 2 * STEP),
        buttons,
        // The row holds a mark, the name, and 17 columns of size and date
        // before the scroller; protection bits and comment show if room is left.
        name_width: (((pane - 16 - 8) / FONT) as usize).saturating_sub(18).clamp(8, 30),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(layout: &Layout) {
        let all = layout.path.iter().chain(&layout.list).chain(&layout.status).chain(&layout.volumes).chain(&layout.buttons).chain([&layout.detail]);
        for rect in all {
            assert!(rect.x >= 0 && rect.y >= 0 && rect.w > 8 && rect.h >= 12, "{rect:?}");
            assert!(rect.x + rect.w <= layout.width && rect.y + rect.h <= layout.height, "{rect:?} in {}x{}", layout.width, layout.height);
        }
    }

    #[test]
    fn fits_the_screen() {
        for (w, h) in [(640, 200), (640, 256), (640, 480), (1280, 1024), (320, 200)] {
            let layout = layout(w, h, 5);
            inside(&layout);
            assert!(layout.width + 8 <= w.max(308) && layout.height + 13 + 11 <= h.max(200), "{w}x{h}: {}x{}", layout.width, layout.height);
            assert_eq!((layout.volumes.len(), layout.buttons.len()), (5, BUTTONS.len()));
        }
        assert_eq!(layout(640, 200, 20).volumes.len(), MAX_VOLUMES);
        assert_eq!(layout(640, 256, 0).name_width, 17);
    }

    #[test]
    fn no_overlap_between_rows() {
        let l = layout(640, 256, 8);
        assert!(l.path[0].y + l.path[0].h <= l.list[0].y && l.list[0].y + l.list[0].h <= l.status[0].y);
        assert!(l.status[0].y + l.status[0].h <= l.detail.y && l.detail.y + l.detail.h <= l.volumes[0].y);
        assert!(l.volumes[0].y + l.volumes[0].h <= l.buttons[0].y && l.buttons[0].y + l.buttons[0].h <= l.buttons[6].y);
        assert!(l.path[0].x + l.path[0].w <= l.path[1].x && l.buttons[0].x + l.buttons[0].w <= l.buttons[1].x);
    }

    #[test]
    fn keys() {
        assert_eq!(for_key(b'C'), Some(Command::Copy));
        assert_eq!(for_key(b'\t'), Some(Command::OtherPane));
        assert_eq!(for_key(b'x'), None);
        let mut keys: Vec<u8> = BUTTONS.iter().map(|b| b.2).collect();
        keys.dedup();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), BUTTONS.len());
        assert!(BUTTONS.iter().all(|b| b.1.to_ascii_lowercase().contains(&format!("_{}", b.2 as char))));
    }
}
