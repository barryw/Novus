//! What can be read on a screen that shows a picture's colours: which pen
//! stands out against another, the pens for the menus and requesters of
//! such a screen, and a text made fit for a requester. No operating system
//! here.

use crate::ilbm::Rgb;
use std::ffi::CString;

/// The least difference in brightness, of 255, between a text and its
/// ground for the text to count as readable.
pub const READABLE: u32 = 80;

/// How bright a colour looks, 0 to 255.
pub fn brightness(colour: Rgb) -> u32 {
    (colour[0] as u32 * 299 + colour[1] as u32 * 587 + colour[2] as u32 * 114) / 1000
}

/// The colour a pen shows. A pen beyond the palette wraps round, as a pen
/// with more bits than the screen has planes does.
fn colour(palette: &[Rgb], pen: usize) -> Option<Rgb> {
    palette.get(pen % palette.len().max(1)).copied()
}

/// How far apart in brightness two pens are; 0 without a palette.
pub fn contrast(palette: &[Rgb], a: usize, b: usize) -> u32 {
    match (colour(palette, a), colour(palette, b)) {
        (Some(a), Some(b)) => brightness(a).abs_diff(brightness(b)),
        _ => 0,
    }
}

/// The pen, of those the palette has, that stands out most against the pen
/// `ground`, and by how much. The lowest such pen wins a tie. `None`
/// without a palette.
pub fn text_pen(palette: &[Rgb], ground: usize) -> Option<(u8, u32)> {
    let pens = palette.len().min(256);
    (0..pens).map(|pen| (pen as u8, contrast(palette, pen, ground))).max_by_key(|(pen, contrast)| (*contrast, core::cmp::Reverse(*pen)))
}

/// The pens a screen is given so that its menus and requesters can be read
/// in a picture's colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    /// The darker pen of the pair that the menus are drawn in: their text.
    pub dark: u8,
    /// The lighter pen of the pair: the menus' bar and panels.
    pub light: u8,
    /// A pen apart from both, for what is selected: the title bar of the
    /// active window. `dark` where the palette has no third colour.
    pub fill: u8,
    /// The pen of the pair that stands out more against `fill`.
    pub fill_text: u8,
    /// The pen that stands out most against pen 0, which is the ground of
    /// every window: a requester's text.
    pub text: u8,
}

/// Chooses a screen's pens among the first `pens` of `palette`. `None` with
/// fewer than two.
///
/// The menus' pair is the two pens furthest apart in brightness. Intuition
/// marks the menu item under the pointer by complementing it, so where
/// `complemented` says that `palette` has the colour of every pen value of
/// the screen (the last pen is then the complement of the first), a pair
/// whose complements are far apart as well is preferred, as long as the
/// pair itself stays readable: of the pairs [`READABLE`] apart, if there
/// are any, the one whose nearer of the two contrasts is greatest.
pub fn choose(palette: &[Rgb], pens: usize, complemented: bool) -> Option<Choice> {
    let bright: Vec<u32> = palette.iter().map(|colour| brightness(*colour)).collect();
    let pens = pens.min(bright.len()).min(256);
    let apart = |a: usize, b: usize| bright[a].abs_diff(bright[b]);
    let last = bright.len().saturating_sub(1);
    // ponytail: every pair is tried, 32,640 for 256 pens; a sort by brightness if that is ever slow.
    let (a, b) = (0..pens).flat_map(|a| (a + 1..pens).map(move |b| (a, b))).max_by_key(|&(a, b)| {
        let plain = apart(a, b);
        let marked = if complemented { plain.min(apart(last - a, last - b)) } else { plain };
        (plain.min(READABLE), marked, plain, core::cmp::Reverse((a, b)))
    })?;
    let (dark, light) = if bright[a] <= bright[b] { (a, b) } else { (b, a) };
    // A third pen at least half of `READABLE` from both, on which one of the two stands out most.
    let nearer = |pen: usize| apart(pen, dark).min(apart(pen, light));
    let further = |pen: usize| apart(pen, dark).max(apart(pen, light));
    let fill = (0..pens).filter(|pen| nearer(*pen) >= READABLE / 2).max_by_key(|pen| (further(*pen), core::cmp::Reverse(*pen))).unwrap_or(dark);
    let fill_text = if apart(fill, light) >= apart(fill, dark) { light } else { dark };
    let text = text_pen(&palette[..pens], 0)?.0;
    Some(Choice { dark: dark as u8, light: light as u8, fill: fill as u8, fill_text: fill_text as u8, text })
}

/// The longest line and the most lines Intuition's requester is given here.
const LINE: usize = 70;
pub const LINES: usize = 12;

/// A text broken at spaces into lines no wider than `room`, as `width`
/// measures them, and no more than `rows` of them (or [`LINES`]). A line
/// that is carried over is indented two spaces more than its first part.
/// `None` when it does not fit: a word is too wide, or there are too many
/// lines.
pub fn fit(text: &str, room: u32, rows: usize, width: impl Fn(&str) -> u32) -> Option<String> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let hang = " ".repeat(line.len() - line.trim_start().len() + 2);
        let mut words = line.split(' ');
        let mut current = words.next().unwrap_or_default().to_string();
        for word in words {
            let joined = format!("{current} {word}");
            // Runs of spaces and the indent stay with what is before them.
            if word.is_empty() || current.trim().is_empty() || width(&joined) <= room {
                current = joined;
            } else {
                lines.push(current.trim_end().to_string());
                current = format!("{hang}{word}");
            }
        }
        lines.push(current.trim_end().to_string());
    }
    (lines.len() <= rows.min(LINES) && lines.iter().all(|line| width(line) <= room)).then(|| lines.join("\n"))
}

/// A text as a requester takes it: every `%` doubled, since the text is a
/// format; lines cut to 70 bytes and the text to 12 lines, with `...` where
/// something was cut; characters outside ASCII replaced by `?`.
pub fn requester_text(text: &str) -> CString {
    let mut out = String::new();
    let lines: Vec<&str> = text.lines().collect();
    for (index, line) in lines.iter().take(LINES).enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if index == LINES - 1 && lines.len() > LINES {
            out.push_str("...");
            break;
        }
        let start = out.len();
        for character in line.chars() {
            let piece = match character {
                '%' => "%%".to_string(),
                ' '..='~' => character.to_string(),
                _ => "?".to_string(),
            };
            if out.len() - start + piece.len() > LINE - 3 {
                out.push_str("...");
                break;
            }
            out.push_str(&piece);
        }
    }
    // Only printable ASCII and newlines went in.
    CString::new(out).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Rgb = [0, 0, 0];
    const WHITE: Rgb = [255, 255, 255];
    const GREY: Rgb = [128, 128, 128];

    #[test]
    fn the_pen_furthest_from_the_ground_is_chosen() {
        assert_eq!(text_pen(&[BLACK, WHITE, GREY], 1), Some((0, 255)));
        assert_eq!(text_pen(&[GREY, WHITE, [10, 10, 10], BLACK], 1), Some((3, 255)));
        // Against a dark ground the lightest; the lowest pen of equals.
        assert_eq!(text_pen(&[BLACK, GREY, WHITE, WHITE], 0), Some((2, 255)));
        // A ground pen the screen has no plane for wraps round.
        assert_eq!(text_pen(&[BLACK, WHITE], 2), Some((1, 255)));
        assert_eq!(text_pen(&[GREY, GREY], 1), Some((0, 0)));
        assert_eq!(text_pen(&[], 1), None);
        assert_eq!(contrast(&[], 0, 1), 0);
        assert!(contrast(&[BLACK, GREY], 0, 1) >= READABLE);
        assert!(contrast(&[[0, 0, 255], BLACK], 0, 1) < READABLE);
    }

    #[test]
    fn a_screens_pens_are_chosen_from_its_palette() {
        // The picture the menus were first looked at with: 32 colours from blue to yellow.
        let ramp: Vec<Rgb> = (0..32u8).map(|i| [8 * i, 40 + 5 * i, 255 - 8 * i]).collect();
        let chosen = choose(&ramp, 32, true).unwrap();
        assert_eq!(chosen, Choice { dark: 0, light: 31, fill: 9, fill_text: 31, text: 31 });
        assert!(contrast(&ramp, 0, 31) >= READABLE && contrast(&ramp, 9, 31) >= READABLE);
        // Two colours: the fill is one of them, written in the other.
        assert_eq!(choose(&[WHITE, BLACK], 2, true), Some(Choice { dark: 1, light: 0, fill: 1, fill_text: 0, text: 1 }));
        let palette = [BLACK, [100, 100, 100], [110, 110, 110], WHITE, GREY, GREY, GREY, GREY];
        assert_eq!(choose(&palette, 4, false).map(|chosen| (chosen.dark, chosen.light)), Some((0, 3)));
        // A pair that is its own complement; then one whose complements look more alike than another's.
        let palette = [BLACK, [20, 20, 20], GREY, GREY, GREY, GREY, [230, 230, 230], WHITE];
        assert_eq!(choose(&palette, 8, true).map(|chosen| (chosen.dark, chosen.light)), Some((0, 7)));
        let palette = [BLACK, WHITE, GREY, GREY, GREY, GREY, [200, 200, 200], [10, 10, 10]];
        assert_eq!(choose(&palette, 8, false).map(|chosen| (chosen.dark, chosen.light)), Some((0, 1)));
        assert_eq!(choose(&palette, 8, true).map(|chosen| (chosen.dark, chosen.light)), Some((7, 1)));
        // Only the first pens are candidates, and one pen is no pair.
        assert_eq!(choose(&[BLACK, GREY, WHITE, WHITE], 2, false).map(|chosen| (chosen.dark, chosen.light, chosen.fill)), Some((0, 1, 0)));
        assert_eq!(choose(&[BLACK], 1, false), None);
        assert_eq!(choose(&[], 0, true), None);
    }

    #[test]
    fn texts_are_broken_to_fit() {
        let eight = |text: &str| 8 * text.len() as u32;
        let report = "pic.iff: IFF ILBM\n  Size         320 x 256 pixels at (0, 0)\n\n  Planes       5";
        // Wide enough: as it was.
        assert_eq!(fit(report, 8 * 41, 12, eight).as_deref(), Some(report));
        // A line too wide is broken at the last space that fits, the rest indented under its start.
        assert_eq!(fit(report, 8 * 34, 12, eight).as_deref(), Some("pic.iff: IFF ILBM\n  Size         320 x 256 pixels at\n    (0, 0)\n\n  Planes       5"));
        // Not at the spaces of the indent or of a run: what follows them goes on the next line whole.
        assert_eq!(fit("  Size         320 x 256", 8 * 14, 12, eight).as_deref(), Some("  Size\n    320 x 256"));
        // A word wider than the room, or more lines than allowed, does not fit.
        assert_eq!(fit("SYS:a/very/long/path.iff", 8 * 20, 12, eight), None);
        assert_eq!(fit(report, 8 * 34, 4, eight), None);
        assert_eq!(fit(&"x\n".repeat(LINES + 1), 80, 99, eight), None);
        assert!(fit(&"word ".repeat(200), 8 * 30, 99, eight).is_none());
        assert!(fit(&"word ".repeat(60), 8 * 30, 99, eight).is_some_and(|text| text.lines().all(|line| line.len() <= 30)));
    }

    #[test]
    fn requester_texts_fit_and_take_no_arguments() {
        assert_eq!(requester_text("25% of it\nsecond").to_bytes(), b"25%% of it\nsecond");
        let long = "x".repeat(200);
        let cut = requester_text(&long);
        assert_eq!(cut.to_bytes().len(), LINE);
        assert!(cut.to_bytes().ends_with(b"..."));
        let many = (0..20).map(|line| line.to_string()).collect::<Vec<_>>().join("\n");
        let cut = requester_text(&many);
        assert_eq!(cut.to_bytes().split(|byte| *byte == b'\n').count(), LINES);
        assert!(cut.to_bytes().ends_with(b"\n..."));
        assert_eq!(requester_text("caf\u{e9}\0").to_bytes(), b"caf??");
        // A percent sign is never split from its double by the cut.
        let percents = requester_text(&"%".repeat(100));
        assert!(percents.to_bytes().len() <= LINE && percents.to_bytes().iter().filter(|byte| **byte == b'%').count() % 2 == 0);
    }
}
