//! A [`Terminal`] on a [`Console`]: the text model's cells as ECMA-48
//! control sequences, which an Amiga console window and a terminal emulator
//! both understand.

use crate::host::{Attr, BOLD, Console, ITALIC, Input, Key, REVERSE, Terminal};

pub struct Ansi<'c> {
    console: Box<dyn Console + 'c>,
    size: (usize, usize),
    /// The style the console is drawing in.
    style: u16,
}

impl<'c> Ansi<'c> {
    pub fn new(mut console: Box<dyn Console + 'c>) -> Ansi<'c> {
        let size = console.size().unwrap_or((24, 80));
        Ansi {
            console,
            size,
            style: 0,
        }
    }

    fn control(&mut self, sequence: &str) {
        self.console.write("\x1b[");
        self.console.write(sequence);
    }
}

impl Drop for Ansi<'_> {
    fn drop(&mut self) {
        self.console.flush();
    }
}

impl Input for Ansi<'_> {
    fn timed(&self) -> bool {
        self.console.timed()
    }

    fn read_key(&mut self, tenths: u16) -> Key {
        self.console.flush();
        self.console.read_key(tenths)
    }
}

impl Terminal for Ansi<'_> {
    fn size(&self) -> (usize, usize) {
        self.size
    }

    fn colours(&self) -> bool {
        false
    }

    fn set_attr(&mut self, attr: Attr) {
        if attr.style != self.style {
            self.style = attr.style;
            let mut sequence = String::from("0");
            for (bit, code) in [(REVERSE, ";7"), (BOLD, ";1"), (ITALIC, ";3")] {
                if attr.style & bit != 0 {
                    sequence.push_str(code);
                }
            }
            sequence.push('m');
            self.control(&sequence);
        }
    }

    fn write(&mut self, text: &str) {
        self.console.write(text);
    }

    fn goto(&mut self, row: usize, column: usize) {
        self.control(&format!("{};{}H", row + 1, column + 1));
    }

    /// ponytail: the console scrolls all its rows, the upper window's too;
    /// the text model paints that again before the next input.
    fn new_line(&mut self, _top: usize) {
        self.console.write("\n");
    }

    fn erase_line(&mut self) {
        self.control("K");
    }

    fn clear(&mut self) {
        self.control("H");
        self.control("J");
    }

    fn flush(&mut self) {
        self.console.flush();
    }
}
