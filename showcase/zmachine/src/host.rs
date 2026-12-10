//! What the interpreter needs from the machine it runs on. The engine and the
//! views are portable and reach the machine only through these traits;
//! `platform` implements them for AmigaOS and for a development host, and a
//! port to another machine implements them again.
//!
//! - [`Input`]: keys, with a time limit, and the pointer.
//! - [`Terminal`]: a grid of character cells (versions 1 to 5).
//! - [`Surface`]: a frame of pens and a palette, with a font (version 6).
//! - [`Console`]: a text window driven by ECMA-48 control sequences, which
//!   `view::ansi` turns into a [`Terminal`].
//! - [`Stream`]: standard input and output, for redirected play.
//! - [`Storage`]: files, for stories, pictures and saved games.
//! - [`Speaker`]: sampled sound, one sound at a time.
//!
//! A platform's screen is a [`Device`]: one [`Terminal`] and [`Surface`].

/// `set_text_style` bits.
pub const REVERSE: u16 = 1;
pub const BOLD: u16 = 2;
pub const ITALIC: u16 = 4;

/// The Z-machine colours of the default background and text.
pub const BLACK: u8 = 2;
pub const WHITE: u8 = 9;

/// One key press, or the reason there was none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    /// A character typed, as Unicode, or a key of ZSCII's below it: Delete
    /// (8), Return (13), Escape (27), the cursor keys and function keys
    /// (129 to 154).
    Char(u16),
    /// Version 6's mouse, as ZSCII has it: a click (254), a double click
    /// (253), a menu choice (252). Apart from `Char`, where 252 to 254 are
    /// the letters ü, ý and þ.
    Mouse(u16),
    /// Only input that can be timed reports this.
    #[allow(dead_code)]
    Timeout,
    Eof,
}

/// Keys and the pointer.
pub trait Input {
    /// True when keys arrive one at a time, unechoed, and a wait for one
    /// can be timed.
    fn timed(&self) -> bool;
    /// Waits for a key: ZSCII, with 254 for a click. `tenths`, if not zero,
    /// limits the wait in tenths of a second.
    fn read_key(&mut self, tenths: u16) -> Key;
    /// The keys typed so far, waiting a tenth of a second for more; none
    /// where waits cannot be timed.
    fn typed(&mut self) -> Vec<Key> {
        let mut keys = Vec::new();
        while self.timed() {
            match self.read_key(1) {
                Key::Timeout => break,
                Key::Eof => {
                    keys.push(Key::Eof);
                    break;
                }
                key => keys.push(key),
            }
        }
        keys
    }
    /// Where the pointer is, in pixels, and which buttons are down (bit 0
    /// the left).
    fn mouse(&self) -> (usize, usize, u16) {
        (0, 0, 0)
    }
    /// Where the last click was, in pixels.
    fn click(&self) -> (usize, usize) {
        (0, 0)
    }
    /// The menu and the entry, both counted from 0, of the last menu
    /// choice (ZSCII 252).
    fn picked(&self) -> (usize, usize) {
        (0, 0)
    }
}

/// How text looks: `set_text_style` bits, the Z-machine colours (2 to 12)
/// of text and background, and whether the characters are font 3's
/// pictures (Standard §16) rather than text.
#[derive(Clone, Copy, PartialEq)]
pub struct Attr {
    pub style: u16,
    pub foreground: u8,
    pub background: u8,
    pub graphics: bool,
}

/// A grid of character cells with a cursor, zero-based, that the text model
/// of versions 1 to 5 draws on. Keys come from it too.
pub trait Terminal: Input {
    /// Rows and columns.
    fn size(&self) -> (usize, usize);
    /// True when the colours of an [`Attr`] show.
    fn colours(&self) -> bool;
    /// True when it draws font 3, the character graphics of an [`Attr`].
    fn graphics(&self) -> bool {
        false
    }
    /// How the text written from now on looks; erasing fills with its background.
    fn set_attr(&mut self, attr: Attr);
    /// Writes at the cursor, which moves right.
    fn write(&mut self, text: &str);
    fn goto(&mut self, row: usize, column: usize);
    /// Moves the cursor from `row` to the start of the next row. On the
    /// bottom row the rows from `top` down scroll up by one first; those
    /// above stay.
    fn new_line(&mut self, top: usize, row: usize);
    /// Erases from the cursor to the end of its row.
    fn erase_line(&mut self);
    /// Erases everything.
    fn clear(&mut self);
    /// True when clicks come as keys, with [`Input::click`] in pixels.
    fn clicks(&self) -> bool {
        false
    }
    /// Shows what was written and marks the cursor while a key is awaited,
    /// or stops marking it. A terminal that marks it itself does nothing.
    fn show_cursor(&mut self, _shown: bool) {}
    /// Shows what was written.
    fn flush(&mut self);
}

/// A rectangle of the frame, in pixels from its top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

/// A font of the system's, for version 6's font 1: lines `height` pixels
/// high, the rows of a character of `font` (eight high) starting `drop`
/// rows down so that the baselines meet, and the 256 characters of ISO
/// 8859-1, each its width and `height` rows of bits, the top bit the pixel
/// `bearing` left of the character's origin, where a character may ink.
pub struct Face {
    pub height: usize,
    pub drop: usize,
    pub bearing: usize,
    pub glyphs: Vec<(u16, Vec<u32>)>,
}

/// Where version 6's frame of pens is shown. Keys and the pointer come from
/// it too.
pub trait Surface: Input {
    /// The 256 characters of ISO 8859-1, eight rows of bits each, the
    /// leftmost pixel in the top bit. The error says why there are none.
    fn font(&self) -> Result<Vec<[u8; 8]>, String>;
    /// The font `name` (`helvetica.font`) `size` pixels high, or why not.
    fn face(&self, name: &str, size: u16) -> Result<Face, String> {
        let _ = (name, size);
        Err("fonts of the system's are only on AmigaOS".into())
    }
    /// Shows an area of the frame, which is `width` pixels a row.
    fn show(&mut self, frame: &[u8], width: usize, area: Area);
    /// Moves what an area shows up by `distance` lines, if it can, and
    /// fills the lines left at the bottom with `pen` until they are shown
    /// again.
    fn scroll(&mut self, area: Area, distance: usize, pen: u8) -> bool;
    /// Sets the 16 pens' colours, as 0x0RGB.
    fn palette(&mut self, colours: &[u16; 16]);
    /// Shows `menus` in their order, each a title and its entries, in place
    /// of any shown before; none takes them all away. False, with none
    /// shown, where menus cannot be.
    fn set_menus(&mut self, _menus: &[Vec<String>]) -> bool {
        false
    }
}

/// A screen of the program's own: text cells for versions 1 to 5, a frame
/// for version 6.
pub trait Device: Terminal + Surface {}
impl<T: Terminal + Surface + ?Sized> Device for T {}

/// An interactive text window that takes ECMA-48 control sequences (an
/// Amiga console window, a terminal emulator), in the machine's character
/// set.
pub trait Console: Input {
    /// Rows and columns, if the window says.
    fn size(&mut self) -> Option<(usize, usize)>;
    /// Text and control sequences, written at the next `flush`.
    fn write(&mut self, text: &str);
    fn flush(&mut self);
}

/// Standard input and output, when they are files or pipes: lines in, a
/// transcript out. As [`Input`], the next character, with a line end as
/// Return.
pub trait Stream: Input {
    /// The next line, without its line end; `None` at the end of input.
    fn read_line(&mut self) -> Option<String>;
    /// Text, written at the next `flush`.
    fn write(&mut self, text: &str);
    fn flush(&mut self);
}

/// Files, named as the machine names them. Text is in the machine's
/// character set.
pub trait Storage {
    fn read(&mut self, name: &str) -> Result<Vec<u8>, String>;
    fn write(&mut self, name: &str, data: &[u8]) -> Result<(), String>;
    /// Adds text to the end of a file, which is made if it is not there.
    fn append(&mut self, name: &str, text: &str) -> Result<(), String>;
    fn read_text(&mut self, name: &str) -> Result<String, String>;
}

/// Sampled sound: one sound plays at a time, as the Z-machine plays one
/// sample at a time.
pub trait Speaker {
    /// Makes 8-bit signed PCM, recorded at `rate` Hz, ready to play as sound
    /// `id`. The error says why it cannot be.
    fn load(&mut self, id: u16, pcm: &[i8], rate: u32) -> Result<(), String>;
    /// Forgets sound `id`, stopping it if it is playing.
    fn unload(&mut self, id: u16);
    /// Plays sound `id` in place of any other, at `volume` 1 to 8 (8 the
    /// loudest), `plays` times or, with `None`, until stopped. False if it
    /// cannot.
    fn play(&mut self, id: u16, volume: u8, plays: Option<u16>) -> bool;
    /// Stops the sound playing. A stopped sound has not ended.
    fn stop(&mut self);
    /// True, once, when the sound last played has ended by itself.
    fn ended(&mut self) -> bool;
}
