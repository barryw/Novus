//! The text model of versions 1 to 5: the Z-machine's screen ([`Io`]) on a
//! [`Terminal`].
//!
//! The lower window is a scrolling stream: text is word-wrapped and enters
//! at the bottom row, or from version 5 at the top after the window is
//! erased, and the rows below the upper window scroll. The upper window
//! (and the version 3 status line above it) is kept as a grid of character
//! cells and painted over the top rows whenever the program waits for input.
//!
//! The text model draws on a [`Terminal`]: a console window, or a screen of
//! the program's own. Without one the screen is "plain": no upper window,
//! and the commands read are echoed, so that the output on the [`Stream`]
//! is a complete transcript.

use super::font3::stand_in;
use crate::engine::{Io, Line};
use crate::host::{Attr, BLACK, Key, REVERSE, Stream, Terminal, WHITE};

#[derive(Clone, Copy)]
struct Cell {
    character: char,
    attr: Attr,
}

/// Waits for a key from the terminal, its cursor shown.
fn wait_key(terminal: &mut dyn Terminal, tenths: u16) -> Key {
    terminal.show_cursor(true);
    let key = terminal.read_key(tenths);
    terminal.show_cursor(false);
    key
}

/// The text of cells; font 3 as stand-ins, with `graphics` false.
fn text(cells: &[Cell], graphics: bool) -> String {
    cells
        .iter()
        .map(|cell| match cell.attr.graphics && !graphics {
            true => stand_in(cell.character),
            false => cell.character,
        })
        .collect()
}

/// Writes cells at the terminal's cursor, a run of one look at a time.
fn draw(terminal: &mut dyn Terminal, cells: &[Cell]) {
    let graphics = terminal.graphics();
    for run in cells.chunk_by(|a, b| a.attr == b.attr) {
        terminal.set_attr(run[0].attr);
        terminal.write(&text(run, graphics));
    }
}

/// The text model of versions 1 to 5.
pub struct Screen<'t> {
    /// Where the screen is shown; `None` for a plain screen.
    terminal: Option<Box<dyn Terminal + 't>>,
    /// Standard input and output.
    stream: Box<dyn Stream + 't>,
    /// Keys come from the terminal. Otherwise lines and keys are read from
    /// the stream, and the lines are echoed.
    keys: bool,
    /// The lower window's text, with the commands read, also goes to the
    /// stream.
    transcript: bool,
    rows: usize,
    columns: usize,
    /// The version 3 status line, which occupies the top row.
    status: Option<Vec<Cell>>,
    upper: Vec<Vec<Cell>>,
    /// Zero-based row and column of the upper window's cursor.
    cursor: (usize, usize),
    /// True while the upper window is selected.
    in_upper: bool,
    attr: Attr,
    /// The word being assembled for the lower window.
    word: Vec<Cell>,
    /// Spaces seen since the last word, and how the first of them looks.
    /// They are written only if another word follows on the same line.
    spaces: usize,
    space_attr: Attr,
    /// Row and column of the lower window's cursor.
    row: usize,
    column: usize,
    /// The story's version.
    version: u8,
    /// Lines scrolled since the player last had a chance to read.
    lines: usize,
    /// Whether the machine's character set has a character.
    charset: fn(char) -> bool,
    /// The line being typed. It outlives a timed read that runs out of time.
    partial: String,
    /// The characters left over it started with, which the story printed:
    /// the transcript has them already.
    left: String,
    /// The input ended at a [MORE] prompt; every read reports it.
    ended: bool,
}

impl Drop for Screen<'_> {
    fn drop(&mut self) {
        self.flush();
    }
}

impl<'t> Screen<'t> {
    pub fn new(
        terminal: Option<Box<dyn Terminal + 't>>,
        stream: Box<dyn Stream + 't>,
        keys: bool,
        transcript: bool,
        charset: fn(char) -> bool,
        version: u8,
    ) -> Screen<'t> {
        let (rows, columns) = terminal
            .as_ref()
            .map_or((24, 80), |terminal| terminal.size());
        let attr = Attr {
            style: 0,
            foreground: WHITE,
            background: BLACK,
            graphics: false,
        };
        let mut screen = Screen {
            terminal,
            stream,
            keys,
            transcript,
            rows,
            columns,
            status: None,
            upper: Vec::new(),
            cursor: (0, 0),
            in_upper: false,
            attr,
            word: Vec::new(),
            spaces: 0,
            space_attr: attr,
            row: rows - 1,
            column: 0,
            version,
            lines: 0,
            ended: false,
            charset,
            partial: String::new(),
            left: String::new(),
        };
        screen.clear(false);
        screen
    }

    /// Rows the status line and upper window take from the top.
    fn reserved(&self) -> usize {
        self.status.is_some() as usize + self.upper.len()
    }

    /// An erased cell, in the current colours.
    fn blank(&self) -> Cell {
        Cell {
            character: ' ',
            attr: Attr {
                style: 0,
                graphics: false,
                ..self.attr
            },
        }
    }

    /// Clears the screen and puts the lower window's cursor at the left of
    /// its top row, or else of the bottom row.
    fn clear(&mut self, top: bool) {
        self.word.clear();
        self.spaces = 0;
        self.row = if top { self.reserved() } else { self.rows - 1 };
        let (blank, row) = (self.blank().attr, self.row);
        if let Some(terminal) = &mut self.terminal {
            terminal.set_attr(blank);
            terminal.clear();
            terminal.goto(row, 0);
        }
        self.column = 0;
        self.lines = 0;
    }

    /// The lower window's cursor to the start of the next row, the rows
    /// below the upper window scrolling if it is on the bottom one.
    fn line_feed(&mut self) {
        let (top, row) = (self.reserved(), self.row);
        if let Some(terminal) = &mut self.terminal {
            terminal.new_line(top, row);
        }
        self.row = (row + 1).min(self.rows - 1);
        self.column = 0;
    }

    // ---- Output ----

    fn print_lower(&mut self, character: char) {
        // The last column stays empty: consoles differ on what filling it does.
        let width = self.columns - 1;
        match character {
            '\n' => {
                self.end_word();
                self.spaces = 0;
                self.new_line();
            }
            ' ' => {
                self.end_word();
                if self.spaces == 0 {
                    self.space_attr = self.attr;
                }
                self.spaces += 1;
            }
            _ => {
                self.word.push(Cell {
                    character,
                    attr: self.attr,
                });
                if self.word.len() >= width {
                    self.end_word();
                }
            }
        }
    }

    fn end_word(&mut self) {
        if self.word.is_empty() {
            return;
        }
        let width = self.columns - 1;
        if self.column > 0 && self.column + self.spaces + self.word.len() > width {
            self.spaces = 0;
            self.new_line();
        }
        // Spaces that open a line are indentation and are kept.
        self.spaces = self.spaces.min(width - self.word.len().min(width));
        self.put_spaces();
        let word = std::mem::take(&mut self.word);
        self.put(&word);
    }

    fn put_spaces(&mut self) {
        let spaces = vec![
            Cell {
                character: ' ',
                attr: self.space_attr
            };
            self.spaces
        ];
        self.spaces = 0;
        self.put(&spaces);
    }

    /// Writes cells at the lower window's cursor.
    fn put(&mut self, cells: &[Cell]) {
        if self.transcript {
            self.stream.write(&text(cells, false));
        }
        if let Some(terminal) = &mut self.terminal {
            draw(terminal.as_mut(), cells);
        }
        self.column += cells.len();
    }

    fn new_line(&mut self) {
        if self.transcript {
            self.stream.write("\n");
        }
        let blank = self.blank().attr;
        if let Some(terminal) = &mut self.terminal {
            terminal.set_attr(blank);
        }
        self.line_feed();
        self.lines += 1;
        if self.keys && self.lines + 1 >= self.rows.saturating_sub(self.reserved()) {
            self.more();
        }
    }

    /// Waits for a key before a page the player has not read scrolls away.
    fn more(&mut self) {
        self.paint_upper();
        let prompt: Vec<Cell> = "[MORE]"
            .chars()
            .map(|character| Cell {
                character,
                ..self.blank()
            })
            .collect();
        let row = self.row;
        if let Some(terminal) = &mut self.terminal {
            draw(terminal.as_mut(), &prompt);
        }
        self.flush();
        if let Some(terminal) = &mut self.terminal {
            if !self.ended {
                self.ended = wait_key(terminal.as_mut(), 0) == Key::Eof;
            }
            terminal.goto(row, 0);
            terminal.erase_line();
        }
        self.lines = 0;
    }

    fn print_upper(&mut self, character: char) {
        let (row, column) = self.cursor;
        if character == '\n' {
            self.cursor = (row + 1, 0);
        } else if row < self.upper.len() && column < self.columns {
            self.upper[row][column] = Cell {
                character,
                attr: self.attr,
            };
            self.cursor.1 += 1;
        }
    }

    /// Paints the status line and upper window over the top rows, then puts
    /// the cursor and the look back as the lower window left them: a
    /// console echoes typed keys in that look.
    fn paint_upper(&mut self) {
        let (row, column, attr) = (self.row, self.column, self.attr);
        let Some(terminal) = &mut self.terminal else {
            return;
        };
        if self.status.is_none() && self.upper.is_empty() {
            return;
        }
        for (index, row) in self.status.iter().chain(&self.upper).enumerate() {
            terminal.goto(index, 0);
            draw(terminal.as_mut(), row);
        }
        terminal.goto(row, column);
        terminal.set_attr(attr);
    }

    // ---- Input ----

    fn before_input(&mut self) {
        self.end_word();
        self.put_spaces();
        self.paint_upper();
        self.flush();
        self.lines = 0;
    }

    /// What was typed of the line, for the transcript: not the characters
    /// left over, which the story printed.
    fn transcribe_typed(&mut self) {
        let left = std::mem::take(&mut self.left);
        if self.transcript {
            let typed = self.partial.strip_prefix(&left[..]).unwrap_or(&self.partial);
            self.stream.write(typed);
        }
    }

    /// The line editor for a terminal that leaves echo and editing to the
    /// program: up to `max` characters, ended by Return or by a key of
    /// `terminators` (255 for every function key and click, Standard
    /// §10.5.2.1). Returns early, keeping what was typed, if time runs out.
    fn edit_line(&mut self, tenths: u16, max: usize, terminators: &[u8]) -> Line {
        loop {
            let row = self.row;
            let Some(terminal) = &mut self.terminal else {
                return Line::Eof;
            };
            match wait_key(terminal.as_mut(), tenths) {
                Key::Timeout => return Line::Timeout,
                Key::Eof => return Line::Eof,
                Key::Char(13) => {
                    self.transcribe_typed();
                    if self.transcript {
                        self.stream.write("\n");
                    }
                    self.line_feed();
                    self.flush();
                    return Line::Text(std::mem::take(&mut self.partial));
                }
                Key::Char(8) => {
                    if self.partial.pop().is_some() {
                        self.column -= 1;
                        terminal.goto(row, self.column);
                        terminal.write(" ");
                        terminal.goto(row, self.column);
                    }
                }
                // The function keys and a click (254, Standard §3.8.6) end
                // the line if the story's table has them.
                key @ (Key::Char(129..=154) | Key::Mouse(_)) => {
                    let code = if let Key::Char(code) = key { code } else { 254 };
                    if terminators.contains(&255) || terminators.contains(&(code as u8)) {
                        self.transcribe_typed();
                        self.flush();
                        return Line::Key(std::mem::take(&mut self.partial), code);
                    }
                }
                Key::Char(code) => {
                    let character = char::from_u32(code as u32).filter(|c| !c.is_control());
                    let room = self.column + 2 < self.columns && self.partial.chars().count() < max;
                    if let Some(character) = character.filter(|_| room) {
                        self.partial.push(character);
                        terminal.set_attr(self.attr);
                        terminal.write(character.encode_utf8(&mut [0; 4]));
                        self.column += 1;
                    }
                }
            }
            self.flush();
        }
    }
}

impl Io for Screen<'_> {
    fn size(&self) -> (usize, usize) {
        let rows = if self.terminal.is_some() {
            self.rows.min(254)
        } else {
            255
        };
        (rows, self.columns)
    }

    fn shows(&self, character: char) -> bool {
        (self.charset)(character)
    }

    fn timed(&self) -> bool {
        self.keys
            && self
                .terminal
                .as_ref()
                .is_some_and(|terminal| terminal.timed())
    }

    fn colours(&self) -> bool {
        self.terminal
            .as_ref()
            .is_some_and(|terminal| terminal.colours())
    }

    fn print(&mut self, character: char) {
        // Story files are untrusted: apart from the line end, a control
        // character (CSI, on an Amiga console, is one byte) never reaches
        // the terminal.
        if character.is_control() && character != '\n' {
            return;
        }
        if self.in_upper {
            self.print_upper(character);
        } else {
            self.print_lower(character);
        }
    }

    fn set_status(&mut self, left: &str, right: &str) {
        let mut row = vec![
            Cell {
                character: ' ',
                attr: Attr {
                    style: REVERSE,
                    ..self.attr
                },
            };
            self.columns
        ];
        for (cell, character) in row
            .iter_mut()
            .skip(1)
            .zip(left.chars().filter(|character| !character.is_control()))
        {
            cell.character = character;
        }
        let start = self.columns.saturating_sub(right.chars().count() + 1);
        for (cell, character) in row.iter_mut().skip(start).zip(right.chars()) {
            cell.character = character;
        }
        self.status = Some(row);
    }

    fn split(&mut self, height: usize, clear: bool) {
        let limit = self.rows.saturating_sub(self.status.is_some() as usize + 2);
        let (columns, blank) = (self.columns, self.blank());
        if clear {
            self.upper.clear();
        }
        self.upper
            .resize_with(height.min(limit), || vec![blank; columns]);
        if self.cursor.0 >= self.upper.len() {
            self.cursor = (0, 0);
        }
        // An upper window grown over the lower window's cursor moves it to
        // the line below (Standard §8.7.2.2).
        if self.row < self.reserved() {
            self.row = self.reserved();
            let (row, column) = (self.row, self.column);
            if let Some(terminal) = &mut self.terminal {
                terminal.goto(row, column);
            }
        }
    }

    fn select(&mut self, upper: bool) {
        self.end_word();
        self.in_upper = upper;
        if upper {
            self.cursor = (0, 0);
        }
    }

    fn in_upper(&self) -> bool {
        self.in_upper
    }

    fn erase(&mut self, window: i16) {
        if window == -1 {
            self.upper.clear();
            self.in_upper = false;
        }
        if window != 0 {
            let blank = self.blank();
            for row in &mut self.upper {
                row.fill(blank);
            }
            self.cursor = (0, 0);
        }
        // From version 5 the lower window's cursor goes to its top left
        // (Standard §8.7.3.2.1); before, it stays on the bottom line.
        if window != 1 {
            self.clear(self.version >= 5);
        }
    }

    fn erase_line(&mut self) {
        let ((row, column), blank) = (self.cursor, self.blank());
        if self.in_upper && row < self.upper.len() {
            self.upper[row][column.min(self.columns)..].fill(blank);
        }
    }

    fn set_cursor(&mut self, row: usize, column: usize) {
        if self.in_upper {
            self.cursor = (row.saturating_sub(1), column.saturating_sub(1));
        }
    }

    fn cursor(&self) -> (usize, usize) {
        if self.in_upper {
            (self.cursor.0 + 1, self.cursor.1 + 1)
        } else {
            (self.row + 1, self.column + self.spaces + self.word.len() + 1)
        }
    }

    fn set_style(&mut self, style: u16) {
        self.attr.style = if style == 0 {
            0
        } else {
            self.attr.style | style
        };
    }

    fn set_colour(&mut self, foreground: u16, background: u16) {
        let pick = |colour: u16, current: u8, default: u8| match colour {
            1 => default,
            2..=12 => colour as u8,
            _ => current,
        };
        self.attr.foreground = pick(foreground, self.attr.foreground, WHITE);
        self.attr.background = pick(background, self.attr.background, BLACK);
    }

    /// Font 3 is drawn where the terminal can, and stands in as lines and
    /// corners of punctuation where it cannot.
    fn set_font(&mut self, font: u16) -> bool {
        let available = matches!(font, 1 | 3 | 4);
        if available {
            self.attr.graphics = font == 3;
        }
        available
    }

    fn read_line(&mut self, tenths: u16) -> Line {
        self.read_input(tenths, usize::MAX, &[])
    }

    fn read_input(&mut self, tenths: u16, max: usize, terminators: &[u8]) -> Line {
        self.before_input();
        if self.ended {
            return Line::Eof;
        }
        if self.timed() {
            return self.edit_line(tenths, max, terminators);
        }
        let Some(typed) = self.stream.read_line() else {
            return Line::Eof;
        };
        // The characters left over start the line; the story printed them.
        self.left.clear();
        let text = std::mem::take(&mut self.partial) + &typed;
        if self.keys {
            // The console echoed the line and moved to the next one.
            self.row = (self.row + 1).min(self.rows - 1);
            self.column = 0;
        } else {
            for character in typed.chars().chain(['\n']) {
                self.print_lower(character);
            }
        }
        Line::Text(text)
    }

    fn left_over(&mut self, text: &str) {
        self.partial = text.to_string();
        self.left = text.to_string();
    }

    fn discard_partial(&mut self) {
        self.partial.clear();
        self.left.clear();
    }

    fn read_key(&mut self, tenths: u16) -> Key {
        self.before_input();
        if self.ended {
            return Key::Eof;
        }
        match (self.keys, &mut self.terminal) {
            // A click is 254, single or double (Standard §3.8.6).
            (true, Some(terminal)) => match wait_key(terminal.as_mut(), tenths) {
                Key::Mouse(_) => Key::Mouse(254),
                key => key,
            },
            _ => self.stream.read_key(tenths),
        }
    }

    fn clicks(&self) -> bool {
        self.keys && self.terminal.as_ref().is_some_and(|terminal| terminal.clicks())
    }

    /// The character cell of the last click, counted from 1 (Standard
    /// §10.3.2): the font is one unit wide and high, and topaz 8 by 8
    /// pixels.
    fn click(&self) -> (u16, u16) {
        let (x, y) = self.terminal.as_ref().map_or((0, 0), |terminal| terminal.click());
        ((x / 8 + 1) as u16, (y / 8 + 1) as u16)
    }

    fn flush(&mut self) {
        self.stream.flush();
        if let Some(terminal) = &mut self.terminal {
            terminal.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Screen;
    use crate::engine::{Io, Line};
    use crate::host::{Console, Input, Key, Stream};
    use crate::view::ansi::Ansi;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;

    /// A console of five rows whose every key is the end of input, counting
    /// the waits for one.
    struct Ended(Rc<Cell<usize>>);

    impl Input for Ended {
        fn timed(&self) -> bool {
            true
        }
        fn read_key(&mut self, _tenths: u16) -> Key {
            self.0.set(self.0.get() + 1);
            Key::Eof
        }
    }

    impl Console for Ended {
        fn size(&mut self) -> Option<(usize, usize)> {
            Some((5, 40))
        }
        fn write(&mut self, _text: &str) {}
        fn flush(&mut self) {}
    }

    struct Nothing;

    impl Input for Nothing {
        fn timed(&self) -> bool {
            false
        }
        fn read_key(&mut self, _tenths: u16) -> Key {
            Key::Eof
        }
    }

    impl Stream for Nothing {
        fn read_line(&mut self) -> Option<String> {
            None
        }
        fn write(&mut self, _text: &str) {}
        fn flush(&mut self) {}
    }

    /// A console of five rows and 40 columns that keeps what is written to
    /// it and gives the keys it was given, then the end of input; clicks are
    /// at (`click`) pixels.
    struct Recorded {
        written: Rc<RefCell<String>>,
        keys: VecDeque<Key>,
        click: (usize, usize),
        size: (usize, usize),
    }

    impl Input for Recorded {
        fn timed(&self) -> bool {
            true
        }
        fn read_key(&mut self, _tenths: u16) -> Key {
            self.keys.pop_front().unwrap_or(Key::Eof)
        }
        fn click(&self) -> (usize, usize) {
            self.click
        }
    }

    impl Console for Recorded {
        fn size(&mut self) -> Option<(usize, usize)> {
            Some(self.size)
        }
        fn write(&mut self, text: &str) {
            self.written.borrow_mut().push_str(text);
        }
        fn flush(&mut self) {}
    }

    /// A screen of `version` on a [`Recorded`] console with `keys`; what is
    /// written to the console.
    fn recorded(version: u8, keys: &[Key]) -> (Screen<'static>, Rc<RefCell<String>>) {
        let written = Rc::new(RefCell::new(String::new()));
        let console = Recorded {
            written: written.clone(),
            keys: keys.iter().copied().collect(),
            click: (0, 0),
            size: (5, 40),
        };
        let screen = Screen::new(
            Some(Box::new(Ansi::new(Box::new(console)))),
            Box::new(Nothing),
            true,
            false,
            |_| true,
            version,
        );
        (screen, written)
    }

    fn print(screen: &mut Screen, text: &str) {
        for character in text.chars() {
            screen.print(character);
        }
    }

    /// Standard §8.7.3.1: the upper window is never scrolled. In a console,
    /// which scrolls all its rows on a line feed, the lower window scrolls by
    /// deleting its first row.
    #[test]
    fn the_lower_window_scrolls_under_the_upper_window() {
        let (mut screen, written) = recorded(5, &[]);
        print(&mut screen, "a\n");
        assert!(written.borrow().ends_with("a\n"), "nothing above: a line feed");
        screen.split(1, true);
        written.borrow_mut().clear();
        print(&mut screen, "b\n");
        assert_eq!(*written.borrow(), "b\x1b[2;1H\x1b[M\x1b[5;1H");
    }

    /// Standard §8.7.3.2.1 and §8.7.3.3: from version 5, erasing the lower
    /// window puts its cursor at the top left, and text goes down from there.
    #[test]
    fn version_5_erasing_puts_the_lower_cursor_at_the_top_left() {
        let (mut screen, written) = recorded(5, &[]);
        assert_eq!(screen.cursor(), (5, 1), "a story starts at the bottom");
        screen.erase(-1);
        assert_eq!(screen.cursor(), (1, 1));
        assert!(written.borrow().ends_with("\x1b[1;1H"));
        print(&mut screen, "ab\nc");
        assert_eq!(screen.cursor(), (2, 2));
        // "c" waits for the end of its word.
        assert!(written.borrow().ends_with("ab\n"), "a line feed, no scroll");
        screen.split(2, true);
        screen.erase(0);
        assert_eq!(screen.cursor(), (3, 1), "below the upper window");
    }

    /// Standard §8.7.2.2: in version 4 the lower window's cursor is always on
    /// the bottom line.
    #[test]
    fn version_4_keeps_the_lower_cursor_on_the_bottom_line() {
        let (mut screen, _) = recorded(4, &[]);
        screen.erase(-1);
        assert_eq!(screen.cursor(), (5, 1));
        screen.erase(0);
        assert_eq!(screen.cursor(), (5, 1));
    }

    /// Standard §8.7.2.2: an upper window that grows over the lower window's
    /// cursor moves it down to the line below it.
    #[test]
    fn a_growing_upper_window_moves_the_lower_cursor_down() {
        let (mut screen, written) = recorded(5, &[]);
        screen.erase(-1);
        screen.split(3, true);
        assert_eq!(screen.cursor(), (4, 1));
        assert!(written.borrow().ends_with("\x1b[4;1H"));
    }

    /// Standard §10.5.2.1: from version 5 a key of the story's terminating
    /// characters table ends a line, 255 standing for every function key.
    #[test]
    fn a_key_of_the_table_ends_a_line() {
        let keys = [Key::Char(b'g' as u16), Key::Char(b'o' as u16), Key::Char(129)];
        let (mut screen, _) = recorded(5, &keys);
        assert!(matches!(screen.read_input(0, 10, &[129]), Line::Key(text, 129) if text == "go"));
        let (mut screen, _) = recorded(5, &keys);
        assert!(matches!(screen.read_input(0, 10, &[255]), Line::Key(text, 129) if text == "go"));
        // Not in the table: ignored, and Return ends the line.
        let keys = [Key::Char(b'n' as u16), Key::Char(130), Key::Char(13)];
        let (mut screen, _) = recorded(5, &keys);
        assert!(matches!(screen.read_input(0, 10, &[129]), Line::Text(text) if text == "n"));
        // A click, as 254 (§3.8.6), when the table has it.
        let keys = [Key::Char(b'x' as u16), Key::Mouse(253)];
        let (mut screen, _) = recorded(5, &keys);
        assert!(matches!(screen.read_input(0, 10, &[254]), Line::Key(text, 254) if text == "x"));
        // A click the table lacks is ignored; no more than `max` is typed.
        let keys = [Key::Char(b'x' as u16), Key::Mouse(254), Key::Char(b'y' as u16), Key::Char(13)];
        let (mut screen, _) = recorded(5, &keys);
        assert!(matches!(screen.read_input(0, 1, &[129]), Line::Text(text) if text == "x"));
    }

    /// Standard §15 (`read`): the characters the story left over start the
    /// line, and can be rubbed out like typed ones.
    #[test]
    fn a_line_starts_with_the_characters_left_over() {
        let (mut screen, _) = recorded(5, &[Key::Char(b'k' as u16), Key::Char(13)]);
        print(&mut screen, "loo");
        screen.left_over("loo");
        assert!(matches!(screen.read_input(0, 10, &[]), Line::Text(text) if text == "look"));
        let keys = [Key::Char(8), Key::Char(8), Key::Char(b'x' as u16), Key::Char(13)];
        let (mut screen, written) = recorded(5, &keys);
        print(&mut screen, "look");
        screen.left_over("look");
        assert!(matches!(screen.read_input(0, 10, &[]), Line::Text(text) if text == "lox"));
        assert!(written.borrow().contains("\x1b[5;3Hx"), "x over the first k");
        // They count toward the longest line.
        let (mut screen, _) = recorded(5, &[Key::Char(b'k' as u16), Key::Char(13)]);
        print(&mut screen, "loo");
        screen.left_over("loo");
        assert!(matches!(screen.read_input(0, 3, &[]), Line::Text(text) if text == "loo"));
    }

    /// Beyond Zork's F4 types `EXAMINE ` without Return: the story prints
    /// it and reads again with it left over in the text buffer (Standard
    /// §15, `read`), so the line goes on after it. Skipped without
    /// `stories/beyondzork.z5`.
    #[test]
    fn beyond_zork_reads_on_after_a_function_key() {
        let Ok(story) = std::fs::read("stories/beyondzork.z5") else {
            return;
        };
        let mut keys: Vec<Key> = "begin\r\r  \r ".chars().map(|key| Key::Char(key as u16)).collect();
        keys.push(Key::Char(133 + 3));
        keys.extend("me\r".chars().map(|key| Key::Char(key as u16)));
        let written = Rc::new(RefCell::new(String::new()));
        let console = Recorded {
            written: written.clone(),
            keys: keys.into(),
            click: (0, 0),
            size: (25, 80),
        };
        let screen = Screen::new(Some(Box::new(Ansi::new(Box::new(console)))), Box::new(Nothing), true, false, |_| true, 5);
        let files = Box::new(crate::platform::Files);
        let sounds = Box::new(crate::view::sound::Effects::new(None, None));
        let mut machine = crate::engine::Machine::new(story, String::new(), 1, Box::new(screen), files, sounds);
        machine.run();
        let written = written.borrow();
        let after = &written[written.find("EXAMINE ").expect("F4 typed its command")..];
        assert!(after.contains("You're wearing a pack."), "{after:?}");
    }

    /// Standard §3.8.6 and §10.3.2: from version 5 a click is 254, double or
    /// not, at the character cell it was in, counted from 1.
    #[test]
    fn version_5_gives_a_click_as_254_at_its_cell() {
        let written = Rc::new(RefCell::new(String::new()));
        let console = Recorded {
            written,
            keys: [Key::Mouse(253)].into(),
            click: (17, 9),
            size: (5, 40),
        };
        let mut screen = Screen::new(Some(Box::new(Ansi::new(Box::new(console)))), Box::new(Nothing), true, false, |_| true, 5);
        assert_eq!(screen.read_key(0), Key::Mouse(254));
        assert_eq!(screen.click(), (3, 2));
    }

    /// Ctrl-C at a [MORE] prompt ends the input: the next read reports it
    /// rather than waiting again.
    #[test]
    fn the_end_of_input_at_more_ends_the_next_read() {
        let waits = Rc::new(Cell::new(0));
        let ansi = Ansi::new(Box::new(Ended(waits.clone())));
        let mut screen = Screen::new(Some(Box::new(ansi)), Box::new(Nothing), true, false, |_| true, 3);
        for _ in 0..8 {
            screen.print('x');
            screen.print('\n');
        }
        assert_eq!(waits.get(), 1, "a page went by");
        assert_eq!(screen.read_key(0), Key::Eof);
        assert_eq!(waits.get(), 1, "the end was not waited for again");
    }
}
