//! The Z-machine: memory, instructions, objects, text, and saved games. It
//! is portable: it shows text through [`Io`] and plays sound effects through
//! [`Sounds`], which the views implement, and reads and writes saved games
//! through [`Storage`](crate::host::Storage).

mod machine;
mod objects;
mod save;
#[cfg(test)]
mod tests;
mod text;

use crate::host::Key;
pub use machine::{Halt, Machine, check};

/// `name` with its extension, if its file name has one, replaced by
/// `extension`. A dot that starts a file name does not begin an extension.
pub fn with_extension(name: &str, extension: &str) -> String {
    let file = name.rfind(['/', ':']).map_or(0, |separator| separator + 1);
    let dot = name.rfind('.').filter(|&dot| dot > file);
    // `get` rather than indexing: no panic, and none of its formatting code.
    let stem = dot.and_then(|dot| name.get(..dot)).unwrap_or(name);
    format!("{stem}.{extension}")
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
    /// Version 6: the screen's width and height in pixels, and the font's
    /// width (of `0`) and height.
    fn pixels(&self) -> (u16, u16, u8, u8) {
        let (rows, columns) = self.size();
        ((columns * 8) as u16, (rows * 8) as u16, 8, 8)
    }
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
    /// `set_font`: changes to font 1 (normal), 3 (character graphics) or 4
    /// (fixed pitch) and returns true, or returns false if the screen has
    /// no such font. Fonts 1 and 4 are the same here.
    fn set_font(&mut self, font: u16) -> bool {
        matches!(font, 1 | 4)
    }
    /// True when text printed now belongs in a transcript (output stream 2):
    /// the lower window's.
    fn transcribed(&self) -> bool {
        !self.in_upper()
    }
    /// True when the screen can show the character, and the keyboard type it.
    fn shows(&self, _character: char) -> bool {
        true
    }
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
    /// True when menus can be shown, as `make_menu` makes them.
    fn menus(&self) -> bool {
        false
    }
    /// `make_menu`: menu `number`, 3 or more, with its title and entries, or
    /// with `None` taken away. False if it cannot be.
    fn make_menu(&mut self, _number: u16, _menu: Option<Vec<String>>) -> bool {
        false
    }
    /// True when clicks reach the story as keys: version 5's mouse
    /// (Standard §10.3), on a screen with a pointer.
    fn clicks(&self) -> bool {
        false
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
    /// Pixels `character` takes in the current window's font and style,
    /// for `output_stream` 3 in version 6.
    fn char_width(&self, _character: char) -> u16 {
        8
    }
    /// Reads a line of at most `max` characters, ended by Return or by one
    /// of `terminators` (255 for every function key and click).
    /// Version 5 and later: the next line starts with `text`, characters
    /// the story left over from an interrupted input and has shown itself
    /// (Standard §15, `read`). The line read returns them with the rest,
    /// and they can be rubbed out like typed ones.
    fn left_over(&mut self, text: &str);
    fn read_input(&mut self, tenths: u16, _max: usize, _terminators: &[u8]) -> Line {
        self.read_line(tenths)
    }
}

/// Sound effects as the Z-machine numbers them: 1 and 2 are a high and a
/// low bleep, the story's own sounds 3 and up.
pub trait Sounds {
    /// True if sounds beyond a bleep can play.
    fn available(&self) -> bool;
    /// Bleep 1 or 2.
    fn bleep(&mut self, number: u16);
    /// Loads a sound ahead of playing it.
    fn prepare(&mut self, number: u16);
    /// Plays a sound in place of any other, at `volume` 1 to 8, `plays`
    /// times or, with `None`, until stopped. False if it cannot.
    fn start(&mut self, number: u16, volume: u8, plays: Option<u16>) -> bool;
    /// Stops the sound playing.
    fn stop(&mut self);
    /// Forgets a sound, stopping it if it is playing.
    fn finish_with(&mut self, number: u16);
    /// Version 3: whether the sound repeats until stopped.
    fn loops(&self, number: u16) -> bool;
    /// True, once, when the sound last started has ended by itself.
    fn ended(&mut self) -> bool;
    /// Waits until the sound last started has played once through.
    fn play_through(&mut self);
}
