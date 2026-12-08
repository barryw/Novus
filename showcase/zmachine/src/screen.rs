//! The Z-machine's screen as the engine sees it ([`Io`]), and the text model
//! of versions 1 to 5 that provides it ([`Screen`]).
//!
//! The lower window is a scrolling stream: text is word-wrapped and written
//! at the bottom row. The upper window (and the version 3 status line above
//! it) is kept as a grid of character cells and painted over the top rows
//! whenever the program waits for input.
//!
//! The text model draws on a [`Terminal`]: a console window, or a screen of
//! the program's own. Without one the screen is "plain": no upper window,
//! and the commands read are echoed, so that the output is a complete
//! transcript.

use crate::console;
use std::io::{BufRead, Write};

pub const REVERSE: u16 = 1;
pub const BOLD: u16 = 2;
pub const ITALIC: u16 = 4;

/// The Z-machine colours of the default background and text.
pub const BLACK: u8 = 2;
pub const WHITE: u8 = 9;

/// One key press, as a ZSCII code, or the reason there was none.
pub enum Key {
    Char(u16),
    /// Only a terminal that can time its input reports this.
    #[cfg_attr(not(target_os = "amigaos"), allow(dead_code))]
    Timeout,
    Eof,
}

/// What a request for a line of input produced.
pub enum Line {
    Text(String),
    /// Version 6: the text, ended by a key other than Return.
    Key(String, u16),
    Timeout,
    Eof,
}

/// What the engine asks of the screen, at the level of the Z-machine's
/// instructions. Rows and columns are counted from one, as the story counts
/// them. Version 6's model, with windows measured in pixels, is another
/// implementation of this, and alone has the methods after `flush`, whose
/// positions and sizes are in pixels and whose window numbers take -3 for
/// the current window.
pub trait Io {
    /// Rows and columns, in characters. 255 rows is an endless page, which
    /// a story must not pause.
    fn size(&self) -> (usize, usize);
    /// True when keys can be read with a time limit.
    fn timed(&self) -> bool;
    /// True when `set_colour` shows.
    fn colours(&self) -> bool;
    /// Prints to the selected window.
    fn print(&mut self, character: char);
    /// Sets the version 3 status line: `left` at the left edge, `right` at
    /// the right, in reverse video.
    fn set_status(&mut self, left: &str, right: &str);
    /// `split_window`: gives the upper window `height` rows; `clear` empties
    /// it, as version 3 does.
    fn split(&mut self, height: usize, clear: bool);
    /// `set_window`. Selecting the upper window moves its cursor to the top left.
    fn select(&mut self, upper: bool);
    fn in_upper(&self) -> bool;
    /// `erase_window`: -1 removes the split and clears everything, -2 clears
    /// everything, 0 and 1 clear the lower and upper windows.
    fn erase(&mut self, window: i16);
    /// `erase_line` in the upper window: from the cursor to the end of its row.
    fn erase_line(&mut self);
    /// `set_cursor`.
    fn set_cursor(&mut self, row: usize, column: usize);
    /// `get_cursor`: the selected window's cursor.
    fn cursor(&self) -> (usize, usize);
    /// `set_text_style`: zero clears every style, other values add to it.
    fn set_style(&mut self, style: u16);
    /// `set_colour`: 0 keeps a colour, 1 is the default, 2 to 12 the
    /// standard colours.
    fn set_colour(&mut self, foreground: u16, background: u16);
    /// Reads a line. `tenths`, if not zero, limits the wait in tenths of a
    /// second; what was typed so far is kept for the next call.
    fn read_line(&mut self, tenths: u16) -> Line;
    /// Drops what a timed read collected, when the story abandons the read.
    fn discard_partial(&mut self);
    /// Reads one key. `tenths`, if not zero, limits the wait.
    fn read_key(&mut self, tenths: u16) -> Key;
    /// Shows everything printed so far.
    fn flush(&mut self);

    /// Every window as a new game has it, in the default colours, and the
    /// screen cleared.
    fn restart(&mut self, _foreground: u8, _background: u8) {}
    /// Lays out what was printed and returns a newline interrupt routine
    /// due to run before the rest; with `all`, an unfinished word too.
    /// Call again after running the routine.
    fn settle(&mut self, _all: bool) -> Option<u16> {
        None
    }
    /// `set_window`.
    fn set_window(&mut self, _window: u16) {}
    /// `get_wind_prop`.
    fn property(&self, _window: u16, _property: u16) -> u16 {
        0
    }
    /// `put_wind_prop`.
    fn set_property(&mut self, _window: u16, _property: u16, _value: u16) {}
    fn move_window(&mut self, _window: u16, _y: u16, _x: u16) {}
    fn window_size(&mut self, _window: u16, _height: u16, _width: u16) {}
    /// `window_style`: 0 sets the attributes, 1 adds, 2 removes, 3 flips.
    fn window_style(&mut self, _window: u16, _flags: u16, _operation: u16) {}
    fn set_margins(&mut self, _left: u16, _right: u16, _window: u16) {}
    /// `set_cursor` with its window; -1 hides the cursor and -2 shows it.
    fn set_cursor_in(&mut self, _y: u16, _x: u16, _window: u16) {}
    /// `set_colour` with its window.
    fn set_colour_in(&mut self, _foreground: u16, _background: u16, _window: u16) {}
    /// `scroll_window`: up by `pixels`, or down if negative.
    fn scroll_window(&mut self, _window: u16, _pixels: u16) {}
    /// `mouse_window`: -1 for the whole screen.
    fn set_mouse_window(&mut self, _window: u16) {}
    /// `read_mouse`: y, x, buttons and menu.
    fn mouse(&self) -> [u16; 4] {
        [0; 4]
    }
    /// The last click accepted, relative to the mouse window: (x, y).
    fn click(&self) -> (u16, u16) {
        (0, 0)
    }
    /// `picture_data`: height and width, or for picture 0 the number of
    /// pictures and the release of their file; `None` if not available.
    fn picture_data(&self, _picture: u16) -> Option<(u16, u16)> {
        None
    }
    fn draw_picture(&mut self, _picture: u16, _y: u16, _x: u16) {}
    fn erase_picture(&mut self, _picture: u16, _y: u16, _x: u16) {}
    /// `erase_line`: 1 erases to the end of the line, more erases that
    /// many pixels less one.
    fn erase_pixels(&mut self, _value: u16) {}
    /// `print_table`'s next row: the cursor down a line, at `x`.
    fn next_row(&mut self, _x: u16) {}
    /// The width of a line in a window, for `output_stream` 3.
    fn line_width(&self, _window: u16) -> u16 {
        0
    }
    /// Reads a line of at most `max` characters, ended by Return or by one
    /// of `terminators` (255 for every function key and click).
    fn read_input(&mut self, tenths: u16, _max: usize, _terminators: &[u8]) -> Line {
        self.read_line(tenths)
    }
}

/// How text looks: `set_text_style` bits and the Z-machine colours (2 to 12)
/// of text and background.
#[derive(Clone, Copy, PartialEq)]
pub struct Attr {
    pub style: u16,
    pub foreground: u8,
    pub background: u8,
}

/// A grid of character cells with a cursor, zero-based, that the text model
/// draws on.
pub trait Terminal {
    /// Rows and columns.
    fn size(&self) -> (usize, usize);
    /// True when keys arrive one at a time, unechoed, and can be timed.
    fn timed(&self) -> bool;
    /// True when the colours of an [`Attr`] show.
    fn colours(&self) -> bool;
    /// How the text written from now on looks; erasing fills with its background.
    fn set_attr(&mut self, attr: Attr);
    /// Writes at the cursor, which moves right.
    fn write(&mut self, text: &str);
    fn goto(&mut self, row: usize, column: usize);
    /// On the bottom row: scrolls the rows from `top` down up by one, and
    /// puts the cursor at the start of the new bottom row.
    fn new_line(&mut self, top: usize);
    /// Erases from the cursor to the end of its row.
    fn erase_line(&mut self);
    /// Erases everything.
    fn clear(&mut self);
    /// Waits for one key. `tenths`, if not zero, limits the wait.
    fn read_key(&mut self, tenths: u16) -> Key;
    /// Shows what was written.
    fn flush(&mut self);
}

#[derive(Clone, Copy)]
struct Cell {
    character: char,
    attr: Attr,
}

/// Writes cells at the terminal's cursor, a run of one look at a time.
fn draw(terminal: &mut dyn Terminal, cells: &[Cell]) {
    for run in cells.chunk_by(|a, b| a.attr == b.attr) {
        terminal.set_attr(run[0].attr);
        terminal.write(&run.iter().map(|cell| cell.character).collect::<String>());
    }
}

/// The text model of versions 1 to 5.
pub struct Screen<'t> {
    /// Where the screen is shown; `None` for a plain screen.
    terminal: Option<Box<dyn Terminal + 't>>,
    /// Keys come from the terminal. Otherwise lines and keys are read from
    /// standard input, and the lines are echoed.
    keys: bool,
    /// The lower window's text, with the commands read, also goes to
    /// standard output.
    transcript: bool,
    rows: usize,
    columns: usize,
    /// Transcript bytes not yet written.
    out: Vec<u8>,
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
    /// The line being typed. It outlives a timed read that runs out of time.
    partial: String,
}

impl Drop for Screen<'_> {
    fn drop(&mut self) {
        self.flush();
    }
}

impl<'t> Screen<'t> {
    pub fn new(
        terminal: Option<Box<dyn Terminal + 't>>,
        keys: bool,
        transcript: bool,
    ) -> Screen<'t> {
        let (rows, columns) = terminal
            .as_ref()
            .map_or((24, 80), |terminal| terminal.size());
        let attr = Attr {
            style: 0,
            foreground: WHITE,
            background: BLACK,
        };
        let mut screen = Screen {
            terminal,
            keys,
            transcript,
            rows,
            columns,
            out: Vec::new(),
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
            for cell in cells {
                console::encode(cell.character, &mut self.out);
            }
        }
        if let Some(terminal) = &mut self.terminal {
            draw(terminal.as_mut(), cells);
        }
        self.column += cells.len();
    }

    fn new_line(&mut self) {
        if self.transcript {
            self.out.push(b'\n');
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
            terminal.read_key(0);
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
            match terminal.read_key(tenths) {
                Key::Timeout => return Line::Timeout,
                Key::Eof => return Line::Eof,
                Key::Char(13) => {
                    terminal.new_line(top);
                    if self.transcript {
                        for character in self.partial.chars() {
                            console::encode(character, &mut self.out);
                        }
                        self.out.push(b'\n');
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

    fn read_line(&mut self, tenths: u16) -> Line {
        self.before_input();
        if self.timed() {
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
        if let (true, Some(terminal)) = (self.keys, &mut self.terminal) {
            return terminal.read_key(tenths);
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

    fn flush(&mut self) {
        if !self.out.is_empty() {
            let mut stdout = std::io::stdout().lock();
            // Nothing useful can be done if the output has gone away.
            let _ = stdout.write_all(&self.out);
            let _ = stdout.flush();
            self.out.clear();
        }
        if let Some(terminal) = &mut self.terminal {
            terminal.flush();
        }
    }
}
