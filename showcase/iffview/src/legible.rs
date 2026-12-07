//! What can be read on a screen that shows a picture's colours: which pen
//! stands out against another, and a text made fit for a requester. No
//! operating system here.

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

/// The longest line and the most lines Intuition's requester is given here.
const LINE: usize = 70;
const LINES: usize = 12;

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
