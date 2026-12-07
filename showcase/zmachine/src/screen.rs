//! The Z-machine screen model on a text console.
//!
//! The lower window is a scrolling stream: text is word-wrapped and written
//! at the bottom of the console. The upper window (and the version 3 status
//! line above it) is kept as a grid of characters and painted over the top
//! rows whenever the program waits for input, since scrolling moves it.
//!
//! When input or output is not a console (a file, a pipe), the screen is
//! "plain": no control sequences, no upper window, and the commands read are
//! echoed so that the output is a complete transcript.

use crate::console::{self, Key};
use std::io::{BufRead, Write};

pub const REVERSE: u16 = 1;
pub const BOLD: u16 = 2;
pub const ITALIC: u16 = 4;

/// What a request for a line of input produced.
pub enum Line {
    Text(String),
    Timeout,
    Eof,
}

#[derive(Clone, Copy, PartialEq)]
struct Cell {
    character: char,
    reverse: bool,
}

const BLANK: Cell = Cell {
    character: ' ',
    reverse: false,
};

pub struct Screen {
    /// False for a plain screen.
    pub interactive: bool,
    pub rows: usize,
    pub columns: usize,
    /// Bytes not yet written to the console.
    out: Vec<u8>,
    /// The version 3 status line, which occupies the top row.
    status: Option<Vec<Cell>>,
    upper: Vec<Vec<Cell>>,
    /// Zero-based row and column of the upper window's cursor.
    cursor: (usize, usize),
    /// True while the upper window is selected.
    in_upper: bool,
    style: u16,
    /// The word being assembled for the lower window, already encoded, and
    /// the number of columns it will take.
    word: Vec<u8>,
    word_width: usize,
    /// Spaces seen since the last word. They are written only if another
    /// word follows on the same line.
    spaces: usize,
    /// Column of the lower window's cursor.
    column: usize,
    /// Lines scrolled since the player last had a chance to read.
    lines: usize,
    /// The line being typed. It outlives a timed read that runs out of time.
    partial: String,
}

impl Drop for Screen {
    fn drop(&mut self) {
        if self.interactive {
            self.flush();
            console::set_raw(false);
        }
    }
}

impl Screen {
    pub fn new() -> Screen {
        let interactive = console::interactive();
        if interactive {
            // Raw for the whole session: left to the console, keys typed
            // ahead of a prompt would be echoed into the story's text.
            console::set_raw(true);
        }
        let (rows, columns) = if interactive {
            console::size().unwrap_or((24, 80))
        } else {
            (24, 80)
        };
        let mut screen = Screen {
            interactive,
            rows,
            columns,
            out: Vec::new(),
            status: None,
            upper: Vec::new(),
            cursor: (0, 0),
            in_upper: false,
            style: 0,
            word: Vec::new(),
            word_width: 0,
            spaces: 0,
            column: 0,
            lines: 0,
            partial: String::new(),
        };
        screen.clear();
        screen
    }

    /// Rows the status line and upper window take from the top.
    fn reserved(&self) -> usize {
        self.status.is_some() as usize + self.upper.len()
    }

    fn control(&mut self, sequence: &str) {
        if self.interactive {
            self.out.extend_from_slice(b"\x1b[");
            self.out.extend_from_slice(sequence.as_bytes());
        }
    }

    /// Clears the console and puts the cursor on the bottom row, where the
    /// lower window's text enters.
    fn clear(&mut self) {
        self.word.clear();
        self.word_width = 0;
        self.spaces = 0;
        self.control("H");
        self.control("J");
        self.control(&format!("{};1H", self.rows));
        self.column = 0;
        self.lines = 0;
    }

    pub fn flush(&mut self) {
        let mut stdout = std::io::stdout().lock();
        // Nothing useful can be done if the console has gone away.
        let _ = stdout.write_all(&self.out);
        let _ = stdout.flush();
        self.out.clear();
    }

    // ---- Output ----

    pub fn print(&mut self, character: char) {
        // Story files are untrusted: apart from the line end, a control
        // character (CSI, on an Amiga console, is one byte) never reaches
        // the console.
        if character.is_control() && character != '\n' {
            return;
        }
        if self.in_upper {
            self.print_upper(character);
        } else {
            self.print_lower(character);
        }
    }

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
                self.spaces += 1;
            }
            _ => {
                console::encode(character, &mut self.word);
                self.word_width += 1;
                if self.word_width >= width {
                    self.end_word();
                }
            }
        }
    }

    fn end_word(&mut self) {
        if self.word_width > 0 {
            if self.column > 0 && self.column + self.spaces + self.word_width > self.columns - 1 {
                self.spaces = 0;
                self.new_line();
            }
            // Spaces that open a line are indentation and are kept.
            let spaces = self
                .spaces
                .min(self.columns - 1 - self.word_width.min(self.columns - 1));
            self.out.resize(self.out.len() + spaces, b' ');
            self.column += spaces;
            self.spaces = 0;
        }
        self.out.append(&mut self.word);
        self.column += self.word_width;
        self.word_width = 0;
    }

    fn new_line(&mut self) {
        self.out.push(b'\n');
        self.column = 0;
        self.lines += 1;
        if self.interactive && self.lines + 1 >= self.rows.saturating_sub(self.reserved()) {
            self.paint_upper();
            self.out.extend_from_slice(b"[MORE]");
            self.flush();
            console::read_key(0);
            self.out.push(b'\r');
            self.control("K");
            self.lines = 0;
        }
    }

    fn print_upper(&mut self, character: char) {
        let (row, column) = self.cursor;
        if character == '\n' {
            self.cursor = (row + 1, 0);
        } else if row < self.upper.len() && column < self.columns {
            self.upper[row][column] = Cell {
                character,
                reverse: self.style & REVERSE != 0,
            };
            self.cursor.1 += 1;
        }
    }

    /// Paints the status line and upper window over the top rows, then puts
    /// the cursor back where the lower window left it.
    fn paint_upper(&mut self) {
        if !self.interactive || self.reserved() == 0 {
            return;
        }
        let rows: Vec<Vec<Cell>> = self.status.iter().chain(&self.upper).cloned().collect();
        for (index, row) in rows.iter().enumerate() {
            self.control(&format!("{};1H", index + 1));
            let mut reverse = false;
            for cell in row {
                if cell.reverse != reverse {
                    reverse = cell.reverse;
                    self.control(if reverse { "7m" } else { "0m" });
                }
                console::encode(cell.character, &mut self.out);
            }
            self.control("0m");
        }
        self.control(&format!("{};{}H", self.rows, self.column + 1));
        self.apply_style();
    }

    fn apply_style(&mut self) {
        if !self.interactive {
            return;
        }
        let mut sequence = String::from("\x1b[0");
        for (bit, code) in [(REVERSE, ";7"), (BOLD, ";1"), (ITALIC, ";3")] {
            if self.style & bit != 0 {
                sequence.push_str(code);
            }
        }
        sequence.push('m');
        // Part of the current word, so that it takes effect at the right place.
        self.word.extend_from_slice(sequence.as_bytes());
    }

    /// `set_text_style`: zero clears every style, other values add to it.
    pub fn set_style(&mut self, style: u16) {
        self.style = if style == 0 { 0 } else { self.style | style };
        self.apply_style();
    }

    // ---- Windows ----

    /// Sets the version 3 status line: `left` at the left edge, `right` at
    /// the right, in reverse video.
    pub fn set_status(&mut self, left: &str, right: &str) {
        let mut row = vec![
            Cell {
                character: ' ',
                reverse: true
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

    /// `split_window`: gives the upper window `height` rows.
    pub fn split(&mut self, height: usize, clear: bool) {
        let limit = self.rows.saturating_sub(self.status.is_some() as usize + 2);
        let columns = self.columns;
        if clear {
            self.upper.clear();
        }
        self.upper
            .resize_with(height.min(limit), || vec![BLANK; columns]);
        if self.cursor.0 >= self.upper.len() {
            self.cursor = (0, 0);
        }
    }

    /// `set_window`. Selecting the upper window moves its cursor to the top left.
    pub fn select(&mut self, upper: bool) {
        self.end_word();
        self.in_upper = upper;
        if upper {
            self.cursor = (0, 0);
        }
    }

    /// `erase_window`: -1 removes the split and clears everything, -2 clears
    /// everything, 0 and 1 clear the lower and upper windows.
    pub fn erase(&mut self, window: i16) {
        if window == -1 {
            self.upper.clear();
            self.in_upper = false;
        }
        if window != 0 {
            for row in &mut self.upper {
                row.fill(BLANK);
            }
            self.cursor = (0, 0);
        }
        if window != 1 {
            self.clear();
        }
    }

    /// `erase_line` in the upper window: from the cursor to the end of its row.
    pub fn erase_line(&mut self) {
        let (row, column) = self.cursor;
        if self.in_upper && row < self.upper.len() {
            self.upper[row][column.min(self.columns)..].fill(BLANK);
        }
    }

    /// `set_cursor`, with the Z-machine's one-based row and column.
    pub fn set_cursor(&mut self, row: usize, column: usize) {
        if self.in_upper {
            self.cursor = (row.saturating_sub(1), column.saturating_sub(1));
        }
    }

    pub fn in_upper(&self) -> bool {
        self.in_upper
    }

    /// One-based row and column of the selected window's cursor.
    pub fn cursor(&self) -> (usize, usize) {
        if self.in_upper {
            (self.cursor.0 + 1, self.cursor.1 + 1)
        } else {
            (self.rows, self.column + self.spaces + self.word_width + 1)
        }
    }

    // ---- Input ----

    fn before_input(&mut self) {
        self.end_word();
        self.out.resize(self.out.len() + self.spaces, b' ');
        self.column += self.spaces;
        self.spaces = 0;
        self.paint_upper();
        self.flush();
        self.lines = 0;
    }

    /// Reads a line. `tenths`, if not zero, limits the wait in tenths of a
    /// second; what was typed so far is kept for the next call.
    pub fn read_line(&mut self, tenths: u16) -> Line {
        self.before_input();
        if self.interactive && console::RAW_KEYS {
            return self.edit_line(tenths);
        }
        let mut bytes = Vec::new();
        match std::io::stdin().lock().read_until(b'\n', &mut bytes) {
            Ok(0) | Err(_) => return Line::Eof,
            Ok(_) => {}
        }
        while matches!(bytes.last(), Some(b'\n' | b'\r')) {
            bytes.pop();
        }
        let text = console::decode(&bytes);
        if self.interactive {
            // The console echoed the line and moved to the next one.
            self.column = 0;
        } else {
            for character in text.chars().chain(['\n']) {
                self.print_lower(character);
            }
        }
        Line::Text(text)
    }

    /// The line editor for a raw console, which leaves echo and editing to
    /// the program. Returns early, keeping what was typed, if time runs out.
    fn edit_line(&mut self, tenths: u16) -> Line {
        loop {
            match console::read_key(tenths) {
                Key::Timeout => return Line::Timeout,
                Key::Eof => return Line::Eof,
                Key::Char(13) => {
                    self.out.push(b'\n');
                    self.column = 0;
                    self.flush();
                    return Line::Text(std::mem::take(&mut self.partial));
                }
                Key::Char(8) => {
                    if self.partial.pop().is_some() {
                        self.out.extend_from_slice(b"\x08 \x08");
                        self.column -= 1;
                    }
                }
                Key::Char(code) => {
                    let character = char::from_u32(code as u32).filter(|c| !c.is_control());
                    if let Some(character) = character.filter(|_| self.column + 2 < self.columns) {
                        self.partial.push(character);
                        console::encode(character, &mut self.out);
                        self.column += 1;
                    }
                }
            }
            self.flush();
        }
    }

    /// Drops what a timed read collected, when the game abandons the read.
    pub fn discard_partial(&mut self) {
        self.partial.clear();
    }

    /// Reads one key. `tenths`, if not zero, limits the wait.
    pub fn read_key(&mut self, tenths: u16) -> Key {
        self.before_input();
        if self.interactive {
            return console::read_key(tenths);
        }
        // From a file, the next character; a line end counts as Return.
        let mut stdin = std::io::stdin().lock();
        loop {
            let byte = match stdin.fill_buf() {
                Ok([first, ..]) => *first,
                _ => return Key::Eof,
            };
            stdin.consume(1);
            match byte {
                b'\r' => {}
                b'\n' => return Key::Char(13),
                _ => return Key::Char(byte as u16),
            }
        }
    }
}
