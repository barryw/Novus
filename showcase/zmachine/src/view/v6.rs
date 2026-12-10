//! The screen model of version 6 (Standard §8.8): eight windows measured
//! in pixels, each with its own position, size, cursor, margins, text
//! style, colours and attributes; text in topaz 8 or a font of the
//! system's; pictures from a Blorb file. It draws into a frame of pens, a
//! byte a pixel, that a [`Surface`] shows.
//!
//! A Z-machine pixel is a pixel of the screen. The pictures, made for
//! 320 by 200, are drawn `scale` screen pixels wide each: two on a screen
//! 640 wide.
//!
//! Colours work as Blorb's retro rendering describes Infocom's Amiga and
//! MCGA interpreters: pens 0 and 1 hold the current window's text and
//! background colours, so changing them recolours what is drawn in them,
//! and pens 2 to 15 the palette of the last picture drawn that has its own.
//! A colour already in pen 0 or 1 stays there, so a window with the two
//! colours swapped (Arthur's error line) changes nothing already drawn.
//!
//! The story is told it runs on an Amiga, and the screen works as Infocom's
//! Amiga interpreter did (Frotz's Amiga screen model): erasing or scrolling
//! a window uses the current window's colours, and new colours for window
//! 0 leave the other windows' alone.

use super::blorb::Blorb;
use super::font3::GLYPHS;
use crate::engine::{Io, Line};
use crate::host::{Area, BLACK, BOLD, Face, ITALIC, Key, REVERSE, Surface, WHITE};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Height of topaz's characters, and their width in a font of fixed pitch.
const FONT: usize = 8;
/// Width of a character with no ink, such as a space, in font 1.
const BLANK: u16 = 4;

// Window properties (Standard §8.8.3.2).
const Y: usize = 0;
const X: usize = 1;
const HEIGHT: usize = 2;
const WIDTH: usize = 3;
const CURSOR_Y: usize = 4;
const CURSOR_X: usize = 5;
const LEFT: usize = 6;
const RIGHT: usize = 7;
const ROUTINE: usize = 8;
const COUNTDOWN: usize = 9;
const STYLE: usize = 10;
const COLOUR: usize = 11;
const FONT_NUMBER: usize = 12;
const FONT_SIZE: usize = 13;
const ATTRIBUTES: usize = 14;
const LINES: usize = 15;

// Window attributes.
const WRAP: u16 = 1;
const SCROLL: u16 = 2;
const TRANSCRIPT: u16 = 4;
const BUFFER: u16 = 8;

/// With the styles of a character in the queue: it is in font 3, or in
/// font 4. The style bit `FIXED` asks for fixed pitch too.
const GRAPHIC: u16 = 0x100;
const FIXED_FONT: u16 = 0x200;
const FIXED: u16 = 8;

/// The Z-machine's colours 2 (black) to 12 (dark grey) as 0x0RGB.
const COLOURS: [u16; 11] = [
    0x000, 0xE00, 0x0D0, 0xEE0, 0x00B, 0xE0E, 0x0EE, 0xFFF, 0xBBB, 0x888, 0x555,
];

/// Pictures that Infocom's MCGA graphics split in three: picture, then the
/// two that go below it at its left and right edges (as Frotz has them).
const ZORK_ZERO_SPLIT: [(u16, u16, u16); 4] =
    [(5, 497, 498), (6, 501, 502), (7, 499, 500), (8, 503, 504)];
const ARTHUR_SPLIT: [(u16, u16, u16); 1] = [(54, 170, 171)];

/// Which story this is, where the screen must treat it specially.
#[derive(Clone, Copy, PartialEq)]
pub enum Story {
    ZorkZero,
    Arthur,
    Other,
}

impl Story {
    /// From the header's release number and serial code.
    pub fn of(story: &[u8]) -> Story {
        let release = u16::from_be_bytes([story[2], story[3]]);
        match (release, &story[0x12..0x18]) {
            (0 | 1 | 74 | 96 | 153 | 242 | 296 | 366 | 383 | 392 | 393, serial)
                if [
                    &b"870831"[..],
                    b"871030",
                    b"880114",
                    b"880224",
                    b"880510",
                    b"880830",
                    b"880901",
                    b"881019",
                    b"890323",
                    b"890602",
                    b"890714",
                ]
                .contains(&serial) =>
            {
                Story::ZorkZero
            }
            (40 | 41 | 54 | 63 | 74, b"890502" | b"890504" | b"890606" | b"890622" | b"890714") => {
                Story::Arthur
            }
            _ => Story::Other,
        }
    }

    fn split(self) -> &'static [(u16, u16, u16)] {
        match self {
            Story::ZorkZero => &ZORK_ZERO_SPLIT,
            Story::Arthur => &ARTHUR_SPLIT,
            Story::Other => &[],
        }
    }
}

pub struct V6<'s> {
    surface: Box<dyn Surface + 's>,
    pictures: Option<Rc<Blorb>>,
    story: Story,
    scale: usize,
    width: usize,
    height: usize,
    frame: Vec<u8>,
    /// The part of the frame not yet shown: left, top, right, bottom.
    dirty: Option<(usize, usize, usize, usize)>,
    /// When the frame was last shown.
    shown: Instant,
    /// The input ended, perhaps at a [MORE] prompt; every wait reports it.
    ended: bool,
    /// Eight rows of bits, the leftmost pixel in the top bit, a character.
    font: Vec<[u8; 8]>,
    /// Font 1, where a font of the system's is asked for.
    face: Option<Face>,
    /// The height of a line: of `face`, or of `font`.
    line: usize,
    windows: [[u16; 16]; 8],
    current: usize,
    colours: [u16; 16],
    /// Text printed and not yet laid out, with the style of each character.
    queue: VecDeque<(char, u16)>,
    /// The word being collected while the window buffers text.
    word: VecDeque<(char, u16)>,
    /// The word is being drawn, character by character.
    placing: bool,
    /// A newline waits for the interrupt routine to run first.
    newline_waits: bool,
    /// A newline interrupt routine to run before text continues.
    due: Option<u16>,
    cursor: bool,
    mouse_window: i16,
    /// The last click inside the mouse window, relative to it, from (1, 1).
    click: (u16, u16),
    /// What a timed read had collected.
    partial: String,
    /// The menus `make_menu` made, by number, each a title and its
    /// entries; `None` where the surface cannot show menus.
    menus: Option<BTreeMap<u16, Vec<String>>>,
    /// `read_mouse`'s menu word of the last menu choice: the menu number
    /// above the entry, the title being entry 0.
    menu: u16,
}

impl<'s> V6<'s> {
    /// A screen `width` by `height` pixels. `font` has the 256 characters
    /// of ISO 8859-1, and is font 1 too unless there is a `face`; `scale`
    /// is how wide a picture's pixel is drawn.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        surface: Box<dyn Surface + 's>,
        width: usize,
        height: usize,
        scale: usize,
        font: Vec<[u8; 8]>,
        face: Option<Face>,
        pictures: Option<Rc<Blorb>>,
        story: Story,
    ) -> V6<'s> {
        let mut model = V6 {
            surface,
            pictures,
            story,
            scale,
            width,
            height,
            frame: vec![0; width * height],
            dirty: None,
            shown: Instant::now(),
            ended: false,
            font,
            line: face.as_ref().map_or(FONT, |face| face.height.max(1)),
            face,
            windows: [[0; 16]; 8],
            current: 0,
            colours: [0; 16],
            queue: VecDeque::new(),
            word: VecDeque::new(),
            placing: false,
            newline_waits: false,
            due: None,
            cursor: true,
            mouse_window: 1,
            click: (0, 0),
            partial: String::new(),
            menus: None,
            menu: 0,
        };
        model.menus = model.surface.set_menus(&[]).then(BTreeMap::new);
        model.restart(WHITE, BLACK);
        model
    }

    // ---- Helpers of the engine's side ----

    fn window(&self) -> &[u16; 16] {
        &self.windows[self.current]
    }

    /// A window operand: -3 is the current window.
    fn resolve(&self, window: u16) -> usize {
        if window as i16 == -3 {
            self.current
        } else {
            (window as usize).min(7)
        }
    }

    /// Draws a picture with its top left at (x, y), counted from (1, 1).
    fn draw(&mut self, number: u16, y: usize, x: usize) {
        let Some(pictures) = &self.pictures else {
            return;
        };
        let Some(picture) = pictures.picture(number) else {
            return;
        };
        if picture.pixels.is_empty() {
            return;
        }
        if !pictures.adaptive(number) {
            for (pen, rgb) in picture.palette.iter().enumerate().skip(2).take(14) {
                self.colours[pen] = rgb.iter().fold(0, |colour, &part| {
                    colour << 4 | (part as u16 * 15 + 127) / 255
                });
            }
            self.flush();
            self.surface.palette(&self.colours);
        }
        let (left, top) = (x.saturating_sub(1), y.saturating_sub(1));
        // 256 is no index: the picture has no transparent colour.
        let transparent = picture.transparent.map_or(256, u16::from);
        let rows = picture.pixels.chunks_exact(picture.width);
        for (y, pixels) in (top..self.height).zip(rows) {
            let Some(line) = self.frame[y * self.width..][..self.width].get_mut(left..) else {
                break;
            };
            // The scale is 1 or 2: 40 or 80 columns.
            match self.scale {
                1 => paint::<1>(line, pixels, transparent),
                _ => paint::<2>(line, pixels, transparent),
            }
        }
        let area = self.clip(
            (top + 1) as u16,
            (left + 1) as u16,
            picture.height as u16,
            (picture.width * self.scale) as u16,
        );
        self.touch(area);
    }

    /// Reads one key; a click counts only inside the mouse window.
    fn read_char(&mut self, tenths: u16) -> Key {
        loop {
            let key = self.wait(tenths);
            if let Key::Mouse(253 | 254) = key
                && !self.accept_click()
            {
                continue;
            }
            if key == Key::Mouse(252) {
                self.note_choice();
            }
            if let Key::Char(_) | Key::Mouse(_) = key {
                self.reset_line_counts();
            }
            return key;
        }
    }

    // ---- Layout ----

    /// Units from the cursor to the right margin. Text in window 1 never
    /// wraps, as with Frotz, so that it cannot garble a status line.
    fn units_left(&self) -> u16 {
        if self.current == 1 {
            return 999;
        }
        let window = self.window();
        (window[WIDTH] as i32 - window[RIGHT] as i32 - window[CURSOR_X] as i32 + 1).max(0) as u16
    }

    /// Takes printed text from the queue until it is all laid out or a
    /// newline interrupt is due.
    fn drain(&mut self) {
        while self.due.is_none() {
            if self.newline_waits {
                self.newline_waits = false;
                self.line_feed();
                continue;
            }
            if self.placing {
                match self.word.front() {
                    Some(&(character, style)) => {
                        if self.place_char(character, style) {
                            self.word.pop_front();
                        }
                    }
                    None => self.placing = false,
                }
                continue;
            }
            let Some(&(character, style)) = self.queue.front() else {
                return;
            };
            let buffered = self.window()[ATTRIBUTES] & BUFFER != 0;
            let breaks = character == '\n'
                || character == ' '
                || self
                    .word
                    .back()
                    .is_some_and(|last| last.0 == '-' && character != '-');
            if !self.word.is_empty() && (breaks || !buffered) {
                self.place_word();
                continue;
            }
            self.queue.pop_front();
            if character == '\n' {
                self.new_line();
            } else if buffered {
                self.word.push_back((character, style));
            } else {
                self.word.push_back((character, style));
                self.placing = true;
            }
        }
    }

    /// Starts drawing the word: on a new line if it does not fit on this
    /// one and the window wraps, without the space before it.
    fn place_word(&mut self) {
        let width = self
            .word
            .iter()
            .map(|&(character, style)| self.advance(character, style).1)
            .sum();
        if self.window()[ATTRIBUTES] & WRAP != 0 && self.units_left() < width {
            if self.word.front().is_some_and(|first| first.0 == ' ') {
                self.word.pop_front();
            }
            if self.word.is_empty() {
                return;
            }
            self.new_line();
        }
        self.placing = true;
    }

    /// Draws a character at the cursor; false when a new line came first.
    fn place_char(&mut self, character: char, style: u16) -> bool {
        let window = self.window();
        if self.units_left() < self.advance(character, style).1
            && window[CURSOR_X] > window[LEFT] + 1
        {
            if window[ATTRIBUTES] & WRAP == 0 {
                // Clipped at the right margin.
                return true;
            }
            self.new_line();
            return false;
        }
        self.draw_text(character, style);
        true
    }

    /// Where the ink of a character in `style` starts in its glyph and
    /// how far it moves the cursor. Font 1 gives a character its ink and a
    /// blank column after it, bold and italic a column more each; digits
    /// keep the 8 pixels of the header's '0' and line up in tables. Font 3,
    /// font 4 and the fixed style keep topaz's cell. A font of the system's
    /// gives font 1 its own widths.
    fn advance(&self, character: char, style: u16) -> (u32, u16) {
        if self.fixed(character, style) {
            return (0, FONT as u16);
        }
        let extra = (style & BOLD != 0) as u16 + (style & ITALIC != 0) as u16;
        if let Some(face) = &self.face {
            return (0, face.glyphs.get(code(character)).map_or(0, |glyph| glyph.0) + extra);
        }
        let ink = self.glyph(character).iter().fold(0, |ink, row| ink | row);
        if ink == 0 {
            return (0, BLANK);
        }
        let lead = ink.leading_zeros();
        let span = 8 - lead - ink.trailing_zeros();
        (lead, span as u16 + 1 + extra)
    }

    /// Whether a character in `style` keeps topaz's 8-pixel cell: in font
    /// 3 or 4, in the fixed style, or a digit of topaz.
    fn fixed(&self, character: char, style: u16) -> bool {
        style & (GRAPHIC | FIXED_FONT | FIXED) != 0
            || (self.face.is_none() && character.is_ascii_digit())
    }

    /// The width of `0` in a window's font: the header's unit of width.
    fn zero(&self, window: usize) -> u16 {
        let font = match self.windows[window][FONT_NUMBER] {
            3 => GRAPHIC,
            4 => FIXED_FONT,
            _ => 0,
        };
        self.advance('0', font).1
    }

    /// The rows of a character of topaz; `?` for one not in the font.
    fn glyph(&self, character: char) -> [u8; 8] {
        self.font.get(code(character)).copied().unwrap_or_default()
    }

    /// The style of text printed now: the window's, with its font.
    fn text_style(&self) -> u16 {
        let window = self.window();
        window[STYLE]
            | match window[FONT_NUMBER] {
                3 => GRAPHIC,
                4 => FIXED_FONT,
                _ => 0,
            }
    }

    /// Draws a character at the cursor and moves it on.
    fn draw_text(&mut self, character: char, style: u16) {
        let (lead, advance) = self.advance(character, style);
        let window = &mut self.windows[self.current];
        let (y, x) = (
            (window[Y] + window[CURSOR_Y]) as usize,
            (window[X] + window[CURSOR_X]) as usize,
        );
        window[CURSOR_X] += advance;
        let (top, left) = (y.saturating_sub(2), x.saturating_sub(2));
        let picture = (style & GRAPHIC != 0).then(|| {
            let picture = GLYPHS.get((character as usize).wrapping_sub(32));
            picture.copied().unwrap_or(0).to_be_bytes()
        });
        let topaz = self.glyph(character);
        let fixed = self.fixed(character, style);
        // In font 1 the ink starts the character, a column in for italic,
        // which leans a column either way.
        let italic = (!fixed && style & ITALIC != 0) as u32;
        // Font 3 shows reverse but not bold or italic, which would change
        // its pictures; the Standard asks for no more (§8.1.2).
        let style = if style & GRAPHIC != 0 {
            style & REVERSE
        } else {
            style
        };
        let (ink, paper) = (self.pen(self.current, 0), self.pen(self.current, 8));
        let (ink, paper) = if style & REVERSE != 0 {
            (paper, ink)
        } else {
            (ink, paper)
        };
        let face = self.face.as_ref().filter(|_| !fixed);
        let rows = face.and_then(|face| face.glyphs.get(code(character)));
        let (line, drop) = (self.line, self.face.as_ref().map_or(0, |face| face.drop));
        // Columns left of the origin that the character may ink, over the
        // one before it.
        let bearing = face.map_or(0, |face| face.bearing);
        for row in 0..line {
            let y = top + row;
            if y >= self.height {
                break;
            }
            // The leftmost pixel in the top bit of 32. Font 3 stretches to
            // the line, so that its lines join; topaz starts `drop` rows
            // down, on the baseline of a font of the system's.
            let bits = match (picture, rows) {
                (Some(picture), _) => u32::from(picture[row * FONT / line]) << 24,
                (None, Some((_, rows))) => rows.get(row).copied().unwrap_or(0),
                (None, None) => row
                    .checked_sub(drop)
                    .and_then(|row| topaz.get(row))
                    .map_or(0, |&bits| u32::from(bits) << 24 << lead),
            } >> italic;
            // Italic slants within the cell, where topaz leaves a blank
            // column on either side: the top three eighths a pixel to the
            // right, the bottom two a pixel to the left.
            let bits = match (style & ITALIC != 0, row * 8 / line) {
                (false, _) | (true, 3..=5) => bits,
                (true, 0..=2) => bits >> 1,
                (true, _) => bits << 1,
            };
            let bits = if style & BOLD != 0 {
                bits | bits >> 1
            } else {
                bits
            };
            for column in 0..bearing + advance as usize {
                let Some(x) = (left + column).checked_sub(bearing) else {
                    continue;
                };
                let on = column < 32 && bits & 0x8000_0000 >> column != 0;
                if x < self.width && (on || column >= bearing) {
                    self.frame[y * self.width + x] = if on { ink } else { paper };
                }
            }
        }
        let from = left.saturating_sub(bearing);
        let width = advance + (left - from) as u16;
        let area = self.clip(top as u16 + 1, from as u16 + 1, line as u16, width);
        self.touch(area);
    }

    /// A newline: the cursor to the left margin of the next line, the
    /// window scrolling or the cursor going back to the top at the bottom,
    /// a [MORE] prompt when a window's worth has gone by, and the newline
    /// interrupt when its countdown runs out (Standard §8.8.3.2.2).
    fn new_line(&mut self) {
        if self.countdown() {
            self.newline_waits = true;
            return;
        }
        self.line_feed();
        // A long burst of text shows a tenth of a second at a time rather
        // than all at the next input.
        if self.shown.elapsed() >= Duration::from_millis(100) {
            self.flush();
        }
    }

    /// True when the countdown ran out and the routine is due.
    fn countdown(&mut self) -> bool {
        let window = &mut self.windows[self.current];
        if window[COUNTDOWN] != 0 {
            window[COUNTDOWN] -= 1;
            if window[COUNTDOWN] == 0 && window[ROUTINE] != 0 {
                self.due = Some(window[ROUTINE]);
                return true;
            }
        }
        false
    }

    fn line_feed(&mut self) {
        let (current, line) = (self.current, self.line);
        let window = &mut self.windows[current];
        window[CURSOR_X] = window[LEFT] + 1;
        let scrolls = window[ATTRIBUTES] & SCROLL != 0;
        if window[CURSOR_Y] as usize + 2 * line - 1 > window[HEIGHT] as usize {
            if scrolls {
                let (y, x, height, width) = (window[Y], window[X], window[HEIGHT], window[WIDTH]);
                let area = self.clip(y, x, height, width);
                self.scroll(area, line as isize);
            } else {
                window[CURSOR_Y] = 1;
            }
        } else {
            window[CURSOR_Y] += line as u16;
        }
        let window = &mut self.windows[current];
        if scrolls && window[LINES] as i16 != -999 {
            let above = (window[CURSOR_Y] as usize - 1) / line;
            let below =
                (window[HEIGHT] as usize + 1).saturating_sub(window[CURSOR_Y] as usize) / line;
            window[LINES] = window[LINES].wrapping_add(1);
            if window[LINES] as i16 as isize >= (above + below) as isize - 1 {
                window[LINES] = 0;
                self.more();
            }
        }
    }

    /// Shows [MORE] at the cursor until a key is pressed.
    fn more(&mut self) {
        let window = self.window();
        let (y, x) = (window[CURSOR_Y], window[CURSOR_X]);
        for character in "[MORE]".chars() {
            self.draw_text(character, 0);
        }
        let width = self.windows[self.current][CURSOR_X] - x;
        let _ = self.wait(0);
        self.windows[self.current][CURSOR_X] = x;
        let window = self.window();
        let area = self.clip(window[Y] + y - 1, window[X] + x - 1, self.line as u16, width);
        self.fill(area, self.pen(self.current, 8));
    }

    fn reset_cursor(&mut self, window: usize) {
        let properties = &mut self.windows[window];
        properties[CURSOR_Y] = 1;
        properties[CURSOR_X] = properties[LEFT] + 1;
    }

    fn reset_line_counts(&mut self) {
        for window in &mut self.windows {
            window[LINES] = 0;
        }
    }

    // ---- The frame ----

    /// An area from 1-based screen coordinates, cut to the screen.
    fn clip(&self, y: u16, x: u16, height: u16, width: u16) -> Area {
        let (x, y) = (
            (x as usize).saturating_sub(1).min(self.width),
            (y as usize).saturating_sub(1).min(self.height),
        );
        Area {
            x,
            y,
            width: (width as usize).min(self.width - x),
            height: (height as usize).min(self.height - y),
        }
    }

    fn touch(&mut self, area: Area) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let (right, bottom) = (area.x + area.width, area.y + area.height);
        self.dirty = Some(match self.dirty {
            None => (area.x, area.y, right, bottom),
            Some((x0, y0, x1, y1)) => (
                x0.min(area.x),
                y0.min(area.y),
                x1.max(right),
                y1.max(bottom),
            ),
        });
    }

    fn fill(&mut self, area: Area, pen: u8) {
        for row in area.y..area.y + area.height {
            self.frame[row * self.width + area.x..][..area.width].fill(pen);
        }
        self.touch(area);
    }

    /// Moves an area's pixels up by `distance` lines (down if negative) and
    /// fills those left behind with the background.
    fn scroll(&mut self, area: Area, distance: isize) {
        let shift = distance.unsigned_abs().min(area.height);
        if shift == 0 {
            return;
        }
        // The display moves its pixels too when the scroll is up: what it
        // shows must be the frame as it was.
        self.flush();
        for index in 0..area.height - shift {
            let (to, from) = if distance > 0 {
                (area.y + index, area.y + index + shift)
            } else {
                (
                    area.y + area.height - 1 - index,
                    area.y + area.height - 1 - index - shift,
                )
            };
            self.frame.copy_within(
                from * self.width + area.x..from * self.width + area.x + area.width,
                to * self.width + area.x,
            );
        }
        let vacated = if distance > 0 {
            Area {
                y: area.y + area.height - shift,
                height: shift,
                ..area
            }
        } else {
            Area {
                height: shift,
                ..area
            }
        };
        let paper = self.pen(self.current, 8);
        if distance > 0 && shift < area.height && self.surface.scroll(area, shift, paper) {
            self.fill(vacated, paper);
        } else {
            self.fill(vacated, paper);
            self.touch(area);
        }
    }

    /// The pen of a window's text (`shift` 0) or background (8): pen 1 or 0,
    /// whichever holds the colour, or the pen of a colour above 15 less 16,
    /// which `set_colour` -1 gives, the colour under the cursor (as Frotz).
    fn pen(&self, window: usize, shift: u16) -> u8 {
        let colour = self.windows[window][COLOUR] >> shift & 0xff;
        if colour >= 16 {
            return (colour - 16) as u8 & 15;
        }
        let order = if shift == 0 { [1, 0] } else { [0, 1] };
        let wanted = colour
            .checked_sub(2)
            .and_then(|index| COLOURS.get(index as usize));
        order
            .into_iter()
            .find(|&pen| wanted == Some(&self.colours[pen]))
            .unwrap_or(order[0]) as u8
    }

    /// Puts the current window's colours in pens 0 and 1, which pictures
    /// leave alone. A colour either pen already holds stays where it is, so
    /// a window with the colours swapped changes nothing on the screen.
    fn recolour(&mut self) {
        let colour = self.window()[COLOUR];
        let value = |colour: u16| {
            colour
                .checked_sub(2)
                .and_then(|index| COLOURS.get(index as usize))
                .copied()
        };
        let (ink, paper) = (value(colour & 0xff), value(colour >> 8));
        let before = self.colours;
        for (preferred, wanted, other) in [(0, paper, ink), (1, ink, paper)] {
            if let Some(wanted) = wanted
                && !self.colours[..2].contains(&wanted)
            {
                let pen = if other == Some(self.colours[preferred]) {
                    1 - preferred
                } else {
                    preferred
                };
                self.colours[pen] = wanted;
            }
        }
        if self.colours != before {
            self.surface.palette(&self.colours);
        }
    }

    /// Shows the cursor if it is on, waits for a key, and hides it.
    fn wait(&mut self, tenths: u16) -> Key {
        if self.ended {
            return Key::Eof;
        }
        let window = self.window();
        let cell = self.clip(
            window[Y] + window[CURSOR_Y] - 1,
            window[X] + window[CURSOR_X] - 1,
            self.line as u16,
            FONT as u16,
        );
        let saved: Vec<u8> = (cell.y..cell.y + cell.height)
            .flat_map(|row| self.frame[row * self.width + cell.x..][..cell.width].to_vec())
            .collect();
        if self.cursor {
            self.fill(cell, self.pen(self.current, 0));
        }
        self.flush();
        let key = self.surface.read_key(tenths);
        self.ended = key == Key::Eof;
        // The output a key brings on is a new burst.
        self.shown = Instant::now();
        if self.cursor {
            for (index, row) in (cell.y..cell.y + cell.height).enumerate() {
                self.frame[row * self.width + cell.x..][..cell.width]
                    .copy_from_slice(&saved[index * cell.width..][..cell.width]);
            }
            self.touch(cell);
            self.flush();
        }
        key
    }

    /// True when the last click was inside the mouse window; it is then
    /// kept, relative to that window.
    /// Keeps the menu word of the menu choice just read.
    fn note_choice(&mut self) {
        let (menu, entry) = self.surface.picked();
        let number = self.menus.iter().flat_map(|menus| menus.keys()).nth(menu);
        self.menu = number.map_or(0, |number| number << 8 | (entry as u16 + 1));
    }

    fn accept_click(&mut self) -> bool {
        let (x, y) = self.surface.click();
        let (x, y) = (x as u16 + 1, y as u16 + 1);
        if self.mouse_window < 0 {
            self.click = (x, y);
            return true;
        }
        let window = &self.windows[self.mouse_window as usize];
        let inside = (window[Y]..window[Y] + window[HEIGHT]).contains(&y)
            && (window[X]..window[X] + window[WIDTH]).contains(&x);
        if inside {
            self.click = (x - window[X] + 1, y - window[Y] + 1);
        }
        inside
    }
}

impl Io for V6<'_> {
    fn size(&self) -> (usize, usize) {
        (self.height / self.line, self.width / self.zero(self.current).max(1) as usize)
    }

    fn pixels(&self) -> (u16, u16, u8, u8) {
        let zero = self.zero(self.current).clamp(1, 255) as u8;
        (self.width as u16, self.height as u16, zero, self.line as u8)
    }

    fn timed(&self) -> bool {
        true
    }

    fn colours(&self) -> bool {
        true
    }

    /// The font has the 256 characters of ISO 8859-1.
    fn shows(&self, character: char) -> bool {
        (character as u32) < 256
    }

    /// Text in a window with the transcript attribute (Standard §8.8.3.2.1).
    fn transcribed(&self) -> bool {
        self.window()[ATTRIBUTES] & TRANSCRIPT != 0
    }

    fn print(&mut self, character: char) {
        let character = if character == '\r' { '\n' } else { character };
        self.queue.push_back((character, self.text_style()));
        self.drain();
    }

    /// Font 1 is topaz set proportionally, 4 topaz, 3 the character graphics.
    fn set_font(&mut self, font: u16) -> bool {
        matches!(font, 1 | 3 | 4)
    }

    fn set_status(&mut self, _left: &str, _right: &str) {}

    /// `split_window` in pixels: window 1 takes the top `height` lines and
    /// window 0 the rest; their cursors stay inside them.
    fn split(&mut self, height: usize, _clear: bool) {
        let height = height.min(self.height) as u16;
        let upper = &mut self.windows[1];
        upper[CURSOR_Y] = (upper[CURSOR_Y] + upper[Y]).saturating_sub(1);
        upper[Y] = 1;
        upper[HEIGHT] = height;
        if upper[CURSOR_Y] > height {
            self.reset_cursor(1);
        }
        let lower = &mut self.windows[0];
        let cursor = lower[CURSOR_Y] as i32 + lower[Y] as i32 - 1 - height as i32;
        lower[Y] = 1 + height;
        lower[HEIGHT] = self.height as u16 - height;
        lower[CURSOR_Y] = cursor.max(0) as u16;
        if cursor < 1 {
            self.reset_cursor(0);
        }
    }

    fn select(&mut self, upper: bool) {
        self.set_window(upper as u16);
    }

    /// `print_table` moves the cursor down a row in every window.
    fn in_upper(&self) -> bool {
        true
    }

    /// `erase_window`: -1 clears the screen, unsplits it and selects window
    /// 0; -2 clears the screen; otherwise the window is cleared. All in the
    /// current window's background, as Infocom's Amiga interpreter did.
    fn erase(&mut self, window: i16) {
        let all = Area {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        };
        let paper = self.pen(self.current, 8);
        match window {
            -1 => {
                self.fill(all, paper);
                self.split(0, false);
                self.set_window(0);
                self.reset_cursor(0);
            }
            -2 => self.fill(all, paper),
            _ => {
                let number = self.resolve(window as u16);
                let properties = &self.windows[number];
                let area = self.clip(
                    properties[Y],
                    properties[X],
                    properties[HEIGHT],
                    properties[WIDTH],
                );
                self.fill(area, paper);
                self.reset_cursor(number);
            }
        }
        if window < 0 {
            self.reset_line_counts();
        } else {
            let number = self.resolve(window as u16);
            self.windows[number][LINES] = 0;
        }
    }

    fn erase_line(&mut self) {
        self.erase_pixels(1);
    }

    fn set_cursor(&mut self, row: usize, column: usize) {
        self.set_cursor_in(row as u16, column as u16, self.current as u16);
    }

    fn cursor(&self) -> (usize, usize) {
        (
            self.window()[CURSOR_Y] as usize,
            self.window()[CURSOR_X] as usize,
        )
    }

    fn set_style(&mut self, style: u16) {
        let window = &mut self.windows[self.current];
        window[STYLE] = if style == 0 { 0 } else { window[STYLE] | style };
    }

    fn set_colour(&mut self, foreground: u16, background: u16) {
        self.set_colour_in(foreground, background, self.current as u16);
    }

    fn read_line(&mut self, tenths: u16) -> Line {
        match self.read_input(tenths, 255, &[]) {
            Line::Key(text, _) => Line::Text(text),
            line => line,
        }
    }

    fn left_over(&mut self, text: &str) {
        self.partial = text.to_string();
    }

    fn discard_partial(&mut self) {
        self.partial.clear();
    }

    fn read_key(&mut self, tenths: u16) -> Key {
        self.read_char(tenths)
    }

    fn flush(&mut self) {
        if let Some((x0, y0, x1, y1)) = self.dirty.take() {
            self.surface.show(
                &self.frame,
                self.width,
                Area {
                    x: x0,
                    y: y0,
                    width: x1 - x0,
                    height: y1 - y0,
                },
            );
        }
        self.shown = Instant::now();
    }

    /// Every window as a new game has it (Frotz's `restart_screen`), in
    /// the default colours; then the screen is cleared and unsplit.
    fn restart(&mut self, foreground: u8, background: u8) {
        let size = (self.line as u16) << 8 | self.advance('0', 0).1;
        for window in &mut self.windows {
            *window = [0; 16];
            window[Y] = 1;
            window[X] = 1;
            window[CURSOR_Y] = 1;
            window[CURSOR_X] = 1;
            window[COLOUR] = (background as u16) << 8 | foreground as u16;
            window[FONT_NUMBER] = 1;
            window[FONT_SIZE] = size;
            window[ATTRIBUTES] = BUFFER;
        }
        self.windows[0][ATTRIBUTES] = WRAP | SCROLL | TRANSCRIPT | BUFFER;
        self.windows[0][WIDTH] = self.width as u16;
        self.windows[1][WIDTH] = self.width as u16;
        self.mouse_window = 1;
        self.cursor = true;
        self.queue.clear();
        self.word.clear();
        self.placing = false;
        self.newline_waits = false;
        self.due = None;
        // Text and paper start in pens 1 and 0.
        self.colours = [0; 16];
        self.colours[0] = COLOURS[usize::from(background.clamp(2, 12)) - 2];
        self.colours[1] = COLOURS[usize::from(foreground.clamp(2, 12)) - 2];
        self.surface.palette(&self.colours);
        self.erase(-1);
    }
    /// Lays out text printed so far and returns a newline interrupt routine
    /// that must run before the rest is; with `all`, the word being
    /// collected is laid out too. Call again after running the routine.
    fn settle(&mut self, all: bool) -> Option<u16> {
        loop {
            self.drain();
            if self.due.is_some() || !all || self.word.is_empty() && !self.placing {
                return self.due.take();
            }
            self.place_word();
        }
    }
    /// `set_window`.
    fn set_window(&mut self, window: u16) {
        self.current = self.resolve(window);
        self.recolour();
    }
    /// `get_wind_prop`.
    fn property(&self, window: u16, property: u16) -> u16 {
        self.windows[self.resolve(window)]
            .get(property as usize)
            .copied()
            .unwrap_or(0)
    }
    /// `put_wind_prop`.
    fn set_property(&mut self, window: u16, property: u16, value: u16) {
        let window = self.resolve(window);
        if let Some(slot) = self.windows[window].get_mut(property as usize) {
            *slot = value;
        }
        if property as usize == FONT_NUMBER {
            self.windows[window][FONT_SIZE] = (self.line as u16) << 8 | self.zero(window);
        }
        if property as usize == COLOUR && window == self.current {
            self.recolour();
        }
    }
    /// `move_window`.
    fn move_window(&mut self, window: u16, y: u16, x: u16) {
        let window = &mut self.windows[self.resolve(window)];
        window[Y] = y;
        window[X] = x;
    }
    /// `window_size`.
    fn window_size(&mut self, window: u16, height: u16, width: u16) {
        let window = self.resolve(window);
        let properties = &mut self.windows[window];
        properties[HEIGHT] = height;
        properties[WIDTH] = width;
        if properties[CURSOR_Y] > height || properties[CURSOR_X] > width {
            self.reset_cursor(window);
        }
    }
    /// `window_style`: 0 sets the attributes, 1 adds, 2 removes, 3 flips.
    fn window_style(&mut self, window: u16, flags: u16, operation: u16) {
        let attributes = &mut self.windows[self.resolve(window)][ATTRIBUTES];
        *attributes = match operation {
            0 => flags,
            1 => *attributes | flags,
            2 => *attributes & !flags,
            3 => *attributes ^ flags,
            _ => *attributes,
        };
    }
    /// `set_margins`, moving the cursor inside them if it is outside.
    fn set_margins(&mut self, left: u16, right: u16, window: u16) {
        let window = &mut self.windows[self.resolve(window)];
        window[LEFT] = left;
        window[RIGHT] = right;
        if window[CURSOR_X] <= left || window[CURSOR_X] > window[WIDTH].saturating_sub(right) {
            window[CURSOR_X] = left + 1;
        }
    }
    /// `set_cursor` with its window; -1 hides the cursor and -2 shows it.
    fn set_cursor_in(&mut self, y: u16, x: u16, window: u16) {
        match y as i16 {
            -1 => self.cursor = false,
            -2 => self.cursor = true,
            ..=-3 => {}
            _ => {
                let window = &mut self.windows[self.resolve(window)];
                let y = if y == 0 { window[CURSOR_Y] } else { y };
                let mut x = if x == 0 { window[CURSOR_X] } else { x };
                if x <= window[LEFT] || x > window[WIDTH].saturating_sub(window[RIGHT]) {
                    x = window[LEFT] + 1;
                }
                window[CURSOR_Y] = y;
                window[CURSOR_X] = x;
            }
        }
    }
    /// `set_colour` with its window; -1 is the colour under the cursor. Pens
    /// 0 and 1 change only for the current window's colours.
    fn set_colour_in(&mut self, foreground: u16, background: u16, window: u16) {
        let window = self.resolve(window);
        let old = self.windows[window][COLOUR];
        let properties = &self.windows[window];
        let (y, x) = (
            (properties[Y] + properties[CURSOR_Y]) as usize,
            (properties[X] + properties[CURSOR_X]) as usize,
        );
        let under = (y >= 2 && x >= 2 && y - 2 < self.height && x - 2 < self.width)
            .then(|| self.frame[(y - 2) * self.width + x - 2] as u16 + 16);
        let pick = |colour: u16, old: u16, default: u16| match colour {
            0 => old,
            1 => default,
            2..=12 => colour,
            0xffff => under.unwrap_or(old),
            _ => old,
        };
        let foreground = pick(foreground, old & 0xff, WHITE as u16);
        let background = pick(background, old >> 8, BLACK as u16);
        self.windows[window][COLOUR] = background << 8 | foreground;
        if window == self.current {
            self.recolour();
        }
    }
    /// `scroll_window`: up by `pixels`, or down if negative.
    fn scroll_window(&mut self, window: u16, pixels: u16) {
        let window = &self.windows[self.resolve(window)];
        let area = self.clip(window[Y], window[X], window[HEIGHT], window[WIDTH]);
        self.scroll(area, pixels as i16 as isize);
    }
    /// `mouse_window`: -1 for the whole screen.
    fn set_mouse_window(&mut self, window: u16) {
        self.mouse_window = if window as i16 == -1 {
            -1
        } else {
            self.resolve(window) as i16
        };
    }
    /// `read_mouse`: y, x, buttons and the last menu choice.
    fn mouse(&self) -> [u16; 4] {
        let (x, y, buttons) = self.surface.mouse();
        [y as u16 + 1, x as u16 + 1, buttons, self.menu]
    }
    fn menus(&self) -> bool {
        self.menus.is_some()
    }
    /// A menu needs a title and an entry; Intuition's limits are 31 menus
    /// of 63 entries.
    fn make_menu(&mut self, number: u16, menu: Option<Vec<String>>) -> bool {
        let Some(menus) = &mut self.menus else {
            return false;
        };
        let old = match menu {
            Some(menu)
                if (2..=64).contains(&menu.len())
                    && (menus.len() < 31 || menus.contains_key(&number)) =>
            {
                menus.insert(number, menu)
            }
            None if menus.contains_key(&number) => menus.remove(&number),
            _ => return false,
        };
        let shown: Vec<Vec<String>> = menus.values().cloned().collect();
        if self.surface.set_menus(&shown) {
            return true;
        }
        // Put back what was shown before.
        let menus = self.menus.as_mut().expect("menus were checked");
        match old {
            Some(old) => menus.insert(number, old),
            None => menus.remove(&number),
        };
        let shown: Vec<Vec<String>> = menus.values().cloned().collect();
        self.surface.set_menus(&shown);
        false
    }
    /// The last click accepted, relative to the mouse window: (x, y).
    fn click(&self) -> (u16, u16) {
        self.click
    }
    /// `picture_data`: height and width, and whether the picture can be
    /// drawn; for picture 0, the number of pictures and the release of the
    /// file.
    fn picture_data(&self, picture: u16) -> Option<(u16, u16)> {
        let pictures = self.pictures.as_ref()?;
        if picture == 0 {
            return (pictures.count() > 0).then(|| (pictures.count() as u16, pictures.release()));
        }
        // The pieces a picture was split into stand in for it alone.
        let split = self.story.split();
        if split
            .iter()
            .any(|&(_, left, right)| picture == left || picture == right)
        {
            return None;
        }
        let (width, mut height) = pictures.size(picture)?;
        if let Some(&(_, _, right)) = split.iter().find(|piece| piece.0 == picture) {
            height += pictures.size(right)?.1;
        }
        Some((height as u16, (width * self.scale) as u16))
    }
    /// `draw_picture` at a place in the current window: 0 is the cursor's.
    fn draw_picture(&mut self, picture: u16, y: u16, x: u16) {
        let window = self.window();
        let y = if y == 0 { window[CURSOR_Y] } else { y } as usize + window[Y] as usize - 1;
        let x = if x == 0 { window[CURSOR_X] } else { x } as usize + window[X] as usize - 1;
        if let Some(&(_, left, right)) = self.story.split().iter().find(|piece| piece.0 == picture)
            && let Some(pictures) = &self.pictures
            && let (Some(size), Some(right_size)) = (pictures.size(picture), pictures.size(right))
        {
            // Arthur's pieces sit a little in from the edges, as Frotz has them.
            let inset = if self.story == Story::Arthur {
                self.width / 160
            } else {
                0
            };
            let below = y + size.1;
            self.draw(left, below, x + inset);
            self.draw(
                right,
                below,
                (x + (size.0 - right_size.0) * self.scale).saturating_sub(inset),
            );
        }
        self.draw(picture, y, x);
    }
    /// `erase_picture`: the picture's area in the background colour.
    fn erase_picture(&mut self, picture: u16, y: u16, x: u16) {
        let Some((width, height)) = self
            .pictures
            .as_ref()
            .and_then(|pictures| pictures.size(picture))
        else {
            return;
        };
        let window = self.window();
        let y = if y == 0 { window[CURSOR_Y] } else { y } + window[Y] - 1;
        let x = if x == 0 { window[CURSOR_X] } else { x } + window[X] - 1;
        let area = self.clip(y, x, height as u16, (width * self.scale) as u16);
        self.fill(area, self.pen(self.current, 8));
    }
    /// `erase_line` in pixels: 1 erases to the end of the line.
    fn erase_pixels(&mut self, value: u16) {
        let left = self.units_left();
        let pixels = if value <= 1 || value - 1 > left {
            left
        } else {
            value - 1
        };
        let window = self.window();
        let area = self.clip(
            window[Y] + window[CURSOR_Y] - 1,
            window[X] + window[CURSOR_X] - 1,
            self.line as u16,
            pixels,
        );
        self.fill(area, self.pen(self.current, 8));
    }
    /// `print_table`'s next row: the cursor down a line, at `x`.
    fn next_row(&mut self, x: u16) {
        let window = &mut self.windows[self.current];
        window[CURSOR_Y] += self.line as u16;
        window[CURSOR_X] = x;
    }
    /// The width of a line in a window, for `output_stream` 3 with a width.
    fn line_width(&self, window: u16) -> u16 {
        let window = &self.windows[self.resolve(window)];
        window[WIDTH].saturating_sub(window[LEFT] + window[RIGHT])
    }
    fn char_width(&self, character: char) -> u16 {
        self.advance(character, self.text_style()).1
    }
    /// Reads a line into the current window. `terminators` are the codes
    /// besides Return that end it (255 for every function key); `Line::Key`
    /// reports one. Return also moves to a new line, which may be due an
    /// interrupt: call [`V6::settle`] after.
    fn read_input(&mut self, tenths: u16, max: usize, terminators: &[u8]) -> Line {
        let mut text = std::mem::take(&mut self.partial);
        loop {
            let key = self.wait(tenths);
            let (code, mouse) = match key {
                Key::Timeout => {
                    self.partial = text;
                    return Line::Timeout;
                }
                Key::Eof => return Line::Eof,
                Key::Char(code) => (code, false),
                Key::Mouse(code) => (code, true),
            };
            self.reset_line_counts();
            match code {
                // The function keys and the mouse end the line if they
                // are among the terminators (255: all of them).
                _ if mouse || matches!(code, 129..=154) => {
                    if terminators.contains(&255) || terminators.contains(&(code as u8)) {
                        if code == 252 {
                            self.note_choice();
                        }
                        if code < 253 || self.accept_click() {
                            return Line::Key(text, code);
                        }
                    }
                }
                13 => {
                    self.queue.push_back(('\n', 0));
                    return Line::Text(text);
                }
                8 => {
                    if let Some(character) = text.pop() {
                        let width = self.advance(character, self.text_style()).1;
                        let window = &mut self.windows[self.current];
                        window[CURSOR_X] -= width;
                        let (y, x) = (
                            window[Y] + window[CURSOR_Y] - 1,
                            window[X] + window[CURSOR_X] - 1,
                        );
                        let area = self.clip(y, x, self.line as u16, width);
                        self.fill(area, self.pen(self.current, 8));
                    }
                }
                32..=126 | 160..=255 => {
                    let character = char::from_u32(code as u32).unwrap_or('?');
                    let style = self.text_style();
                    if text.chars().count() < max
                        && self.units_left() >= self.advance(character, style).1
                    {
                        text.push(character);
                        self.draw_text(character, style);
                    }
                }
                _ => {}
            }
        }
    }
}

/// A character's place in a font of ISO 8859-1; `?`'s for one not in it.
fn code(character: char) -> usize {
    if (character as u32) < 256 {
        character as usize
    } else {
        b'?' as usize
    }
}

/// A row of a picture into a row of the frame, each pixel `N` wide and the
/// last cut at the frame's edge; index `transparent` leaves the frame as it
/// was. Not inlined: in `draw` its loop runs short of registers.
#[inline(never)]
fn paint<const N: usize>(line: &mut [u8], pixels: &[u8], transparent: u16) {
    let (cells, cut) = line.as_chunks_mut::<N>();
    for (cells, &pen) in cells.iter_mut().zip(pixels) {
        if u16::from(pen) != transparent {
            *cells = [pen; N];
        }
    }
    if let Some(&pen) = pixels.get(cells.len())
        && u16::from(pen) != transparent
    {
        cut.fill(pen);
    }
}

/// Eight pens of the frame as four bitplanes' bytes, the lowest plane's in
/// the lowest byte and the leftmost pixel in each byte's top bit. Pens
/// above 15 keep their low four bits. Only the Amiga's display uses it.
#[cfg_attr(not(target_os = "amigaos"), allow(dead_code))]
pub fn planar(pens: &[u8; 8]) -> u32 {
    let (left, right) = pens.split_at(4);
    let left = u32::from_be_bytes(left.try_into().unwrap());
    let right = u32::from_be_bytes(right.try_into().unwrap());
    // Each byte holds a pixel of the left four over one of the right four:
    // two 4 by 4 matrices of bits, one byte a row, transposed together.
    let x = (left << 4 & 0xf0f0_f0f0) | (right & 0x0f0f_0f0f);
    let t = (x ^ x >> 14) & 0x0000_cccc;
    let x = x ^ t ^ t << 14;
    let t = (x ^ x >> 7) & 0x00aa_00aa;
    x ^ t ^ t << 7
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Halt, Machine};
    use crate::host::Input;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// What a test surface shows, and the keys it gives.
    #[derive(Default)]
    struct Shown {
        pixels: Vec<u8>,
        width: usize,
        colours: [u16; 16],
        keys: VecDeque<Key>,
        /// Where each click (ZSCII 254 in `keys`) is, and the last one.
        clicks: VecDeque<(usize, usize)>,
        click: (usize, usize),
        waits: usize,
        /// The whole frame as it was at the last `show`.
        frame: Vec<u8>,
        /// Waits for a key when what is shown was not the frame.
        stale: usize,
        /// The menus last shown, and the menu and entry (from 0) of each
        /// choice (ZSCII 252 in `keys`), and the last one.
        menus: Vec<Vec<String>>,
        picks: VecDeque<(usize, usize)>,
        picked: (usize, usize),
    }

    struct Fake(Rc<RefCell<Shown>>);

    impl Surface for Fake {
        fn font(&self) -> Result<Vec<[u8; 8]>, String> {
            Ok(font())
        }
        fn show(&mut self, frame: &[u8], width: usize, area: Area) {
            let mut shown = self.0.borrow_mut();
            shown.width = width;
            shown.frame = frame.to_vec();
            shown.pixels.resize(frame.len(), 0);
            for y in area.y..area.y + area.height {
                let row = y * width + area.x..y * width + area.x + area.width;
                shown.pixels[row.clone()].copy_from_slice(&frame[row]);
            }
        }
        /// As `ScrollRaster` does it.
        fn scroll(&mut self, area: Area, distance: usize, pen: u8) -> bool {
            let mut shown = self.0.borrow_mut();
            let width = shown.width;
            for y in area.y..area.y + area.height - distance {
                let from = (y + distance) * width + area.x;
                shown
                    .pixels
                    .copy_within(from..from + area.width, y * width + area.x);
            }
            for y in area.y + area.height - distance..area.y + area.height {
                shown.pixels[y * width + area.x..][..area.width].fill(pen);
            }
            true
        }
        fn palette(&mut self, colours: &[u16; 16]) {
            self.0.borrow_mut().colours = *colours;
        }
        fn set_menus(&mut self, menus: &[Vec<String>]) -> bool {
            self.0.borrow_mut().menus = menus.to_vec();
            true
        }
    }

    impl Input for Fake {
        fn timed(&self) -> bool {
            false
        }
        fn read_key(&mut self, _tenths: u16) -> Key {
            let mut shown = self.0.borrow_mut();
            shown.waits += 1;
            // Everything drawn is shown before a wait.
            if shown.pixels != shown.frame {
                shown.stale += 1;
            }
            // Snapshots of each wait for a key, as PPM files, when asked for.
            if let Ok(directory) = std::env::var("ZM_SHOTS") {
                let mut ppm = format!(
                    "P6 {} {} 15\n",
                    shown.width,
                    shown.pixels.len() / shown.width.max(1)
                )
                .into_bytes();
                for &pen in &shown.pixels {
                    let colour = shown.colours[pen as usize & 15];
                    ppm.extend([
                        (colour >> 8) as u8,
                        (colour >> 4 & 15) as u8,
                        (colour & 15) as u8,
                    ]);
                }
                std::fs::write(format!("{directory}/wait-{:03}.ppm", shown.waits), ppm).unwrap();
            }
            let key = shown.keys.pop_front();
            if key == Some(Key::Mouse(254)) {
                shown.click = shown.clicks.pop_front().unwrap_or_default();
            }
            if key == Some(Key::Mouse(252)) {
                shown.picked = shown.picks.pop_front().unwrap_or_default();
            }
            key.unwrap_or(Key::Eof)
        }
        fn picked(&self) -> (usize, usize) {
            self.0.borrow().picked
        }
        fn mouse(&self) -> (usize, usize, u16) {
            let (x, y) = self.0.borrow().click;
            (x, y, 0)
        }
        fn click(&self) -> (usize, usize) {
            self.0.borrow().click
        }
    }

    /// A font whose characters are boxes, or the one in `ZM_FONT`: 256
    /// characters of 8 bytes.
    fn font() -> Vec<[u8; 8]> {
        match std::env::var("ZM_FONT")
            .ok()
            .and_then(|path| std::fs::read(path).ok())
        {
            Some(bytes) => bytes
                .chunks_exact(8)
                .map(|glyph| glyph.try_into().unwrap())
                .collect(),
            None => (0..256)
                .map(|code| {
                    if code > 32 {
                        [0, 0x7c, 0x44, 0x44, 0x44, 0x7c, 0, 0]
                    } else {
                        [0; 8]
                    }
                })
                .collect(),
        }
    }

    /// Plays a story on a test surface of 40 or 80 columns with keys (`\n`
    /// for Return, `{x,y}` for a click on that pixel); the result and how
    /// many times it waited for a key.
    fn play(name: &str, columns: usize, keys: &str) -> Option<(Result<(), String>, usize)> {
        play_in(name, columns, keys, None)
    }

    /// [`play`] with font 1 in `face`.
    fn play_in(
        name: &str,
        columns: usize,
        keys: &str,
        face: Option<Face>,
    ) -> Option<(Result<(), String>, usize)> {
        let story = std::fs::read(format!("stories/{name}.z6")).ok()?;
        let pictures = Blorb::parse(std::fs::read(format!("stories/{name}.blb")).ok()?).unwrap();
        let mut shown = Shown::default();
        for (index, part) in keys.split(['{', '}']).enumerate() {
            if index % 2 == 1 {
                let (x, y) = part.split_once(',').unwrap();
                shown.keys.push_back(Key::Mouse(254));
                shown
                    .clicks
                    .push_back((x.parse().unwrap(), y.parse().unwrap()));
            } else {
                shown.keys.extend(
                    part.chars()
                        .map(|key| Key::Char(if key == '\n' { 13 } else { key as u16 })),
                );
            }
        }
        let shown = Rc::new(RefCell::new(shown));
        let kind = Story::of(&story);
        let fake = Fake(shown.clone());
        let model = V6::new(
            Box::new(fake),
            columns * 8,
            200,
            columns / 40,
            font(),
            face,
            Some(Rc::new(pictures)),
            kind,
        );
        let files = Box::new(crate::platform::Files);
        let sounds = Box::new(crate::view::sound::Effects::new(None, None));
        let mut machine = Machine::new(story, String::new(), 1, Box::new(model), files, sounds);
        let result = match machine.run() {
            Halt::Quit => Ok(()),
            Halt::Fault(message) => Err(message),
        };
        let shown = shown.borrow();
        assert_eq!(shown.stale, 0, "waits with the frame not all shown");
        Some((result, shown.waits))
    }

    /// `planar` against the planes built a bit at a time: every pen in
    /// every place, among others.
    #[test]
    fn converts_pens_to_planes() {
        let bitwise = |pens: &[u8; 8]| {
            (0..4).fold(0u32, |planes, plane| {
                let bits = pens
                    .iter()
                    .fold(0u32, |bits, &pen| bits << 1 | (pen as u32 >> plane & 1));
                planes | bits << (8 * plane)
            })
        };
        let mut pens = [3, 14, 0, 9, 15, 6, 1, 12];
        for place in 0..8 {
            for pen in 0..=255 {
                pens[place] = pen;
                assert_eq!(planar(&pens), bitwise(&pens), "{pens:?}");
            }
            pens[place] = (place * 37) as u8;
        }
    }

    /// A long burst of text is shown a tenth of a second at a time, not
    /// only at the next wait for a key.
    #[test]
    fn shows_a_long_burst_as_it_goes() {
        let shown = Rc::new(RefCell::new(Shown::default()));
        let mut model = V6::new(Box::new(Fake(shown.clone())), 320, 200, 1, font(), None, None, Story::Other);
        for character in "a\n".chars() {
            model.print(character);
        }
        assert!(shown.borrow().pixels != model.frame, "a line at once is not shown alone");
        model.shown = Instant::now() - Duration::from_millis(100);
        for character in "b\n".chars() {
            model.print(character);
        }
        assert!(shown.borrow().pixels == model.frame, "a line after a tenth is shown");
    }

    /// The line a scroll leaves shows the window's background, not pen 0,
    /// before the text on it is shown: Zork Zero's is white in pen 1.
    #[test]
    fn scrolling_shows_the_background() {
        let shown = Rc::new(RefCell::new(Shown::default()));
        let font = font();
        let mut model = V6::new(
            Box::new(Fake(shown.clone())),
            320,
            200,
            1,
            font,
            None,
            None,
            Story::Other,
        );
        model.set_colour(2, 9);
        model.erase(-1);
        for character in "x\n".repeat(30).chars() {
            model.print(character);
        }
        let shown = shown.borrow();
        assert!(shown.pixels[192 * 320..].iter().all(|&pen| pen == 1));
    }

    /// Italic in font 4 is topaz slanted within its cell: the top rows a
    /// pixel to the right, the bottom rows a pixel to the left.
    #[test]
    fn italic_slants_in_its_cell() {
        let ink = |style: u16| {
            let shown = Rc::new(RefCell::new(Shown::default()));
            let boxes = vec![[0, 0x7c, 0x44, 0x44, 0x44, 0x7c, 0x40, 0x40]; 256];
            let mut model = V6::new(Box::new(Fake(shown)), 320, 200, 1, boxes, None, None, Story::Other);
            model.set_property(-3i16 as u16, FONT_NUMBER as u16, 4);
            model.set_style(style);
            // The space ends the word, which the window holds until then.
            model.print('x');
            model.print(' ');
            let paper = model.frame[0];
            let row = |row: usize| -> Vec<usize> {
                (0..8).filter(|&x| model.frame[row * 320 + x] != paper).collect()
            };
            [row(1), row(5), row(6)]
        };
        assert_eq!(ink(0), [vec![1, 2, 3, 4, 5], vec![1, 2, 3, 4, 5], vec![1]]);
        assert_eq!(ink(ITALIC), [vec![2, 3, 4, 5, 6], vec![1, 2, 3, 4, 5], vec![0]]);
    }

    /// Font 1 gives a character its ink and a blank column after it, a
    /// blank character 4 pixels; digits keep the 8 of the header's '0'.
    /// Font 4, font 3 and the fixed style keep topaz's 8-pixel cell. Bold
    /// and italic each take a column more.
    #[test]
    fn font_1_is_proportional() {
        let mut glyphs = vec![[0u8; 8]; 256];
        // An 'i' one column wide, at column 3; an 'm' seven wide; a '1'
        // two wide.
        glyphs[b'i' as usize] = [0, 0x10, 0, 0x10, 0x10, 0x10, 0x10, 0];
        glyphs[b'm' as usize] = [0, 0, 0xfc, 0x92, 0x92, 0x92, 0x92, 0];
        glyphs[b'1' as usize] = [0, 0x30, 0x10, 0x10, 0x10, 0x10, 0x10, 0];
        glyphs[b'n' as usize] = [0, 0, 0xf8, 0x84, 0x84, 0x84, 0x84, 0];
        let model = |font: u16, style: u16, text: &str| {
            let shown = Rc::new(RefCell::new(Shown::default()));
            let mut model = V6::new(Box::new(Fake(shown)), 320, 200, 1, glyphs.clone(), None, None, Story::Other);
            model.set_property(-3i16 as u16, FONT_NUMBER as u16, font);
            model.set_style(style);
            // The space ends the word, which the window holds until then.
            for character in text.chars().chain([' ']) {
                model.print(character);
            }
            model
        };
        let advance = |font: u16, style: u16, text: &str| model(font, style, text).window()[CURSOR_X] - 1;
        assert_eq!(advance(1, 0, "i"), 2);
        assert_eq!(advance(1, 0, "m"), 8);
        assert_eq!(advance(1, 0, "1"), 8);
        assert_eq!(advance(1, 0, "i m"), 2 + 4 + 8);
        assert_eq!(advance(1, BOLD, "i"), 3);
        assert_eq!(advance(1, ITALIC, "i"), 3);
        assert_eq!(advance(4, 0, "i m"), 24);
        assert_eq!(advance(3, 0, "i"), 8);
        assert_eq!(advance(1, 8, "i"), 8);
        // The ink moves to the start of the character: "ii" is two columns
        // of ink with one between, from the left edge.
        let pair = model(1, 0, "ii");
        let paper = pair.frame[0];
        let ink: Vec<usize> = (0..8).filter(|&x| pair.frame[3 * 320 + x] != paper).collect();
        assert_eq!(ink, [0, 2]);
        // Italic leans from a column in: an 'n' six wide from column 0 keeps
        // the foot it slants to the left.
        let ink = |font: u16, style: u16, character: char, row: usize| -> Vec<usize> {
            let model = model(font, style, &character.to_string());
            let paper = model.frame[0];
            (0..8).filter(|&x| model.frame[row * 320 + x] != paper).collect()
        };
        assert_eq!(advance(1, ITALIC, "n"), 8);
        assert_eq!(ink(1, ITALIC, 'n', 6), [0, 5]);
        assert_eq!(ink(1, ITALIC, 'i', 1), [2]);
        assert_eq!(ink(1, ITALIC, 'i', 6), [0]);
        // As stream 3 measures it.
        let mut fixed = model(1, 0, "");
        assert_eq!((fixed.char_width('i'), fixed.char_width('0')), (2, 8));
        fixed.set_property(-3i16 as u16, FONT_NUMBER as u16, 4);
        assert_eq!(fixed.char_width('i'), 8);
    }

    /// Zork Zero's opening, a click on the compass's E (to the Kitchen) and
    /// ten commands; `ZM_KEYS` replaces the keys. Skipped without the story
    /// and its pictures.
    #[test]
    fn plays_zork_zero() {
        let keys = std::env::var("ZM_KEYS").unwrap_or_else(|_| " {350,20}inventory\nexamine bones\nnortheast\nlook\nsouthwest\nwest\neast\nsouth\nnorth\nscore\n".into());
        if let Some((result, waits)) = play("zork0", 80, &keys) {
            assert_eq!(result, Ok(()));
            assert!(waits > 10, "{waits} waits");
        }
    }

    #[test]
    fn plays_zork_zero_in_40_columns() {
        let keys =
            std::env::var("ZM_KEYS").unwrap_or_else(|_| " inventory\nnortheast\nlook\n".into());
        if let Some((result, waits)) = play("zork0", 40, &keys) {
            assert_eq!(result, Ok(()));
            assert!(waits > 3, "{waits} waits");
        }
    }

    #[test]
    fn plays_arthur() {
        let keys = std::env::var("ZM_KEYS").unwrap_or_else(|_| {
            " n    look\ninventory\nexamine torque\ntake torque\nnorth\nwait\n".into()
        });
        if let Some((result, waits)) = play("arthur", 80, &keys) {
            assert_eq!(result, Ok(()));
            assert!(waits > 3, "{waits} waits");
        }
    }

    #[test]
    fn plays_shogun() {
        let keys = std::env::var("ZM_KEYS")
            .unwrap_or_else(|_| "     look\ninventory\nwait\nlook\n".into());
        if let Some((result, waits)) = play("shogun", 80, &keys) {
            assert_eq!(result, Ok(()));
            assert!(waits > 3, "{waits} waits");
        }
    }

    /// Ctrl-C at a [MORE] prompt ends the input: the next read reports it
    /// rather than waiting again.
    #[test]
    fn the_end_of_input_at_more_ends_the_next_read() {
        let shown = Rc::new(RefCell::new(Shown::default()));
        let mut model = V6::new(Box::new(Fake(shown.clone())), 320, 200, 1, font(), None, None, Story::Other);
        for _ in 0..40 {
            model.print('x');
            model.print('\n');
        }
        assert_eq!(shown.borrow().waits, 1, "a page went by");
        assert_eq!(model.read_key(0), Key::Eof);
        assert_eq!(shown.borrow().waits, 1, "the end was not waited for again");
    }

    /// Standard §15 (`read`): the characters the story left over start the
    /// line, and can be rubbed out like typed ones.
    #[test]
    fn a_line_starts_with_the_characters_left_over() {
        let shown = Rc::new(RefCell::new(Shown::default()));
        let mut model = V6::new(Box::new(Fake(shown.clone())), 320, 200, 1, font(), None, None, Story::Other);
        model.print('a');
        model.left_over("a");
        shown.borrow_mut().keys.extend([Key::Char(b'b' as u16), Key::Char(13)]);
        assert!(matches!(model.read_input(0, 10, &[]), Line::Text(text) if text == "ab"));
        model.print('a');
        model.print('b');
        model.left_over("ab");
        shown.borrow_mut().keys.extend([Key::Char(8), Key::Char(13)]);
        assert!(matches!(model.read_input(0, 10, &[]), Line::Text(text) if text == "a"));
    }

    /// Menus from 3 up are shown in number order; a choice is ZSCII 252,
    /// and `read_mouse` gives its menu and entry, the title being entry 0.
    #[test]
    fn shows_menus_and_reports_a_choice() {
        let shown = Rc::new(RefCell::new(Shown::default()));
        let mut model = V6::new(Box::new(Fake(shown.clone())), 320, 200, 1, font(), None, None, Story::Other);
        let menu = |names: &[&str]| Some(names.iter().map(|name| name.to_string()).collect());
        assert!(model.menus());
        assert!(model.make_menu(5, menu(&["Tools", "Lamp"])));
        assert!(model.make_menu(3, menu(&["Spells", "Frotz", "Rezrov"])));
        assert!(!model.make_menu(6, menu(&["Empty"])), "a menu needs an entry");
        assert!(!model.make_menu(4, None), "there is no menu 4 to take away");
        assert_eq!(shown.borrow().menus, [menu(&["Spells", "Frotz", "Rezrov"]).unwrap(), menu(&["Tools", "Lamp"]).unwrap()]);
        // Rezrov, then Lamp: one by a key, one ending a line, after an a
        // and a ü, which is a letter, typed.
        shown.borrow_mut().keys.extend([Key::Mouse(252), Key::Char(b'a' as u16), Key::Char(252), Key::Mouse(252)]);
        shown.borrow_mut().picks.extend([(0, 1), (1, 0)]);
        assert_eq!(model.read_key(0), Key::Mouse(252));
        assert_eq!(model.mouse()[3], 3 << 8 | 2);
        assert!(matches!(model.read_input(0, 10, &[255]), Line::Key(text, 252) if text == "aü"));
        assert_eq!(model.mouse()[3], 5 << 8 | 1);
        assert!(model.make_menu(3, None));
        assert_eq!(shown.borrow().menus, [menu(&["Tools", "Lamp"]).unwrap()]);
    }

    #[test]
    fn plays_journey() {
        let keys = std::env::var("ZM_KEYS").unwrap_or_else(|_| "     \n\n\n".into());
        if let Some((result, waits)) = play("journey", 80, &keys) {
            assert_eq!(result, Ok(()));
            assert!(waits > 3, "{waits} waits");
        }
    }

    /// A font with lines 11 pixels high: `A` is 4 pixels of ink in a width
    /// of 5, `0` is 6 wide, the rest 3 wide with no ink; a character of
    /// fixed pitch starts 3 rows down.
    fn face() -> Face {
        Face {
            height: 11,
            drop: 3,
            bearing: 0,
            glyphs: (0..256)
                .map(|code| match code {
                    65 => (5, vec![0xf000_0000; 11]),
                    48 => (6, vec![0; 11]),
                    _ => (3, vec![0; 11]),
                })
                .collect(),
        }
    }

    /// Font 1 in a font of the system's: its widths, lines its height and
    /// the header's units from it; font 4 keeps topaz, on the same baseline.
    #[test]
    fn a_font_of_the_systems_sets_font_1() {
        let shown = Rc::new(RefCell::new(Shown::default()));
        let mut model =
            V6::new(Box::new(Fake(shown)), 640, 200, 2, font(), Some(face()), None, Story::Other);
        assert_eq!(model.pixels(), (640, 200, 6, 11));
        assert_eq!(model.size(), (18, 106));
        assert_eq!(model.windows[0][FONT_SIZE], 11 << 8 | 6);
        for character in "AA\n".chars() {
            model.print(character);
        }
        assert_eq!(model.windows[0][CURSOR_Y], 12);
        model.draw_text('A', FIXED_FONT);
        let (ink, paper) = (model.pen(0, 0), model.pen(0, 8));
        let at = |x: usize, y: usize| model.frame[y * 640 + x];
        for y in 0..11 {
            assert_eq!([at(0, y), at(3, y), at(4, y), at(5, y), at(8, y), at(9, y)], [ink, ink, paper, ink, ink, paper], "row {y}");
        }
        // Topaz's second row, x 1 to 5, three rows into the second line.
        assert_eq!([at(1, 14), at(0, 15), at(1, 15), at(5, 15), at(6, 15)], [paper, paper, ink, ink, paper]);
        assert_eq!(model.windows[0][CURSOR_X], 9);
        // Font 4 is topaz's 8 wide in the font's lines.
        model.set_property(-3i16 as u16, FONT_NUMBER as u16, 4);
        assert_eq!(model.pixels(), (640, 200, 8, 11));
        assert_eq!(model.windows[0][FONT_SIZE], 11 << 8 | 8);
    }

    /// A character's ink left of its origin (helvetica's `j`) goes on the
    /// character before it, over its ink and not its paper.
    #[test]
    fn a_character_inks_left_of_its_origin() {
        let glyphs = (0..256)
            .map(|code| match code {
                65 => (5, vec![0x7800_0000; 8]),
                106 => (3, vec![0xc000_0000; 8]),
                _ => (3, vec![0; 8]),
            })
            .collect();
        let face = Face { height: 8, drop: 0, bearing: 1, glyphs };
        let shown = Rc::new(RefCell::new(Shown::default()));
        let mut model =
            V6::new(Box::new(Fake(shown)), 640, 200, 2, font(), Some(face), None, Story::Other);
        model.draw_text('A', 0);
        model.draw_text('j', 0);
        let (ink, paper) = (model.pen(0, 0), model.pen(0, 8));
        let row: Vec<u8> = model.frame[..8].to_vec();
        assert_eq!(row, [ink, ink, ink, ink, ink, ink, paper, paper]);
    }

    /// Journey in a font of the system's 11 pixels high, or the one in
    /// `ZM_FACE`: its height, its drop, then each character's width and
    /// rows of 32 bits.
    #[test]
    fn plays_journey_in_a_font_of_the_systems() {
        let given = std::env::var("ZM_FACE").ok().and_then(|path| std::fs::read(path).ok()).map(
            |bytes| {
                let height = bytes[0] as usize;
                let glyphs = bytes[2..]
                    .chunks_exact(1 + 4 * height)
                    .map(|glyph| {
                        let rows = glyph[1..].chunks_exact(4);
                        (u16::from(glyph[0]), rows.map(|row| u32::from_be_bytes(row.try_into().unwrap())).collect())
                    })
                    .collect();
                Face { height, drop: bytes[1] as usize, bearing: 0, glyphs }
            },
        );
        let keys = std::env::var("ZM_KEYS").unwrap_or_else(|_| "     \n\n\n".into());
        if let Some((result, waits)) = play_in("journey", 80, &keys, given.or_else(|| Some(face()))) {
            assert_eq!(result, Ok(()));
            assert!(waits > 3, "{waits} waits");
        }
    }
}
