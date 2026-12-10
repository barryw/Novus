//! The text model of versions 1 to 5: the Z-machine's screen ([`Io`]) on a
//! [`Terminal`].
//!
//! The lower window is a scrolling stream: text is word-wrapped and written
//! at the bottom row. The upper window (and the version 3 status line above
//! it) is kept as a grid of character cells and painted over the top rows
//! whenever the program waits for input.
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
    /// Column of the lower window's cursor.
    column: usize,
    /// Lines scrolled since the player last had a chance to read.
    lines: usize,
    /// Whether the machine's character set has a character.
    charset: fn(char) -> bool,
    /// The line being typed. It outlives a timed read that runs out of time.
    partial: String,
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
            column: 0,
            lines: 0,
            ended: false,
            charset,
            partial: String::new(),
        };
        screen.clear();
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

    /// Clears the screen and puts the cursor on the bottom row, where the
    /// lower window's text enters.
    fn clear(&mut self) {
        self.word.clear();
        self.spaces = 0;
        let (blank, bottom) = (self.blank().attr, self.rows - 1);
        if let Some(terminal) = &mut self.terminal {
            terminal.set_attr(blank);
            terminal.clear();
            terminal.goto(bottom, 0);
        }
        self.column = 0;
        self.lines = 0;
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
        let (blank, top) = (self.blank().attr, self.reserved());
        if let Some(terminal) = &mut self.terminal {
            terminal.set_attr(blank);
            terminal.new_line(top);
        }
        self.column = 0;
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
        let bottom = self.rows - 1;
        if let Some(terminal) = &mut self.terminal {
            draw(terminal.as_mut(), &prompt);
        }
        self.flush();
        if let Some(terminal) = &mut self.terminal {
            if !self.ended {
                self.ended = wait_key(terminal.as_mut(), 0) == Key::Eof;
            }
            terminal.goto(bottom, 0);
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
        let (bottom, column, attr) = (self.rows - 1, self.column, self.attr);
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
        terminal.goto(bottom, column);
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

    /// The line editor for a terminal that leaves echo and editing to the
    /// program. Returns early, keeping what was typed, if time runs out.
    fn edit_line(&mut self, tenths: u16) -> Line {
        let (bottom, top) = (self.rows - 1, self.reserved());
        loop {
            let Some(terminal) = &mut self.terminal else {
                return Line::Eof;
            };
            match wait_key(terminal.as_mut(), tenths) {
                Key::Timeout => return Line::Timeout,
                Key::Eof => return Line::Eof,
                Key::Char(13) => {
                    terminal.new_line(top);
                    if self.transcript {
                        self.stream.write(&self.partial);
                        self.stream.write("\n");
                    }
                    self.column = 0;
                    self.flush();
                    return Line::Text(std::mem::take(&mut self.partial));
                }
                Key::Char(8) => {
                    if self.partial.pop().is_some() {
                        self.column -= 1;
                        terminal.goto(bottom, self.column);
                        terminal.write(" ");
                        terminal.goto(bottom, self.column);
                    }
                }
                Key::Char(code) => {
                    let character = char::from_u32(code as u32).filter(|c| !c.is_control());
                    if let Some(character) = character.filter(|_| self.column + 2 < self.columns) {
                        self.partial.push(character);
                        terminal.set_attr(self.attr);
                        terminal.write(character.encode_utf8(&mut [0; 4]));
                        self.column += 1;
                    }
                }
                // No mouse on this screen.
                Key::Mouse(_) => {}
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
        if window != 1 {
            self.clear();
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
            (self.rows, self.column + self.spaces + self.word.len() + 1)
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
        self.before_input();
        if self.ended {
            return Line::Eof;
        }
        if self.timed() {
            return self.edit_line(tenths);
        }
        let Some(text) = self.stream.read_line() else {
            return Line::Eof;
        };
        if self.keys {
            // The console echoed the line and moved to the next one.
            self.column = 0;
        } else {
            for character in text.chars().chain(['\n']) {
                self.print_lower(character);
            }
        }
        Line::Text(text)
    }

    fn discard_partial(&mut self) {
        self.partial.clear();
    }

    fn read_key(&mut self, tenths: u16) -> Key {
        self.before_input();
        if self.ended {
            return Key::Eof;
        }
        match (self.keys, &mut self.terminal) {
            (true, Some(terminal)) => wait_key(terminal.as_mut(), tenths),
            _ => self.stream.read_key(tenths),
        }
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
    use crate::engine::Io;
    use crate::host::{Console, Input, Key, Stream};
    use crate::view::ansi::Ansi;
    use std::cell::Cell;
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

    /// Ctrl-C at a [MORE] prompt ends the input: the next read reports it
    /// rather than waiting again.
    #[test]
    fn the_end_of_input_at_more_ends_the_next_read() {
        let waits = Rc::new(Cell::new(0));
        let ansi = Ansi::new(Box::new(Ended(waits.clone())));
        let mut screen = Screen::new(Some(Box::new(ansi)), Box::new(Nothing), true, false, |_| true);
        for _ in 0..8 {
            screen.print('x');
            screen.print('\n');
        }
        assert_eq!(waits.get(), 1, "a page went by");
        assert_eq!(screen.read_key(0), Key::Eof);
        assert_eq!(waits.get(), 1, "the end was not waited for again");
    }
}
