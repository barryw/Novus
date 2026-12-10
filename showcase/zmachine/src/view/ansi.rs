//! A [`Terminal`] on a [`Console`]: the text model's cells as ECMA-48
//! control sequences, which an Amiga console window and a terminal emulator
//! both understand.

use crate::host::{Attr, BOLD, Console, ITALIC, Input, Key, REVERSE, Terminal};
use std::time::{Duration, Instant};

pub struct Ansi<'c> {
    console: Box<dyn Console + 'c>,
    size: (usize, usize),
    /// The style the console is drawing in.
    style: u16,
    /// When what was written was last shown.
    flushed: Instant,
}

impl<'c> Ansi<'c> {
    pub fn new(mut console: Box<dyn Console + 'c>) -> Ansi<'c> {
        let size = console.size().unwrap_or((24, 80));
        Ansi {
            console,
            size,
            style: 0,
            flushed: Instant::now(),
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
        self.flush();
        let key = self.console.read_key(tenths);
        // The output a key brings on is a new burst.
        self.flushed = Instant::now();
        key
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
    ///
    /// A long burst of output shows a tenth of a second at a time rather
    /// than all at the next input.
    fn new_line(&mut self, _top: usize) {
        self.console.write("\n");
        if self.flushed.elapsed() >= Duration::from_millis(100) {
            self.flush();
        }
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
        self.flushed = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::Ansi;
    use crate::host::{Console, Input, Key, Terminal};
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    /// A console that counts its flushes.
    struct Counted(Rc<Cell<usize>>);

    impl Input for Counted {
        fn timed(&self) -> bool {
            true
        }
        fn read_key(&mut self, _tenths: u16) -> Key {
            Key::Eof
        }
    }

    impl Console for Counted {
        fn size(&mut self) -> Option<(usize, usize)> {
            None
        }
        fn write(&mut self, _text: &str) {}
        fn flush(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    #[test]
    fn shows_a_long_burst_a_tenth_of_a_second_at_a_time() {
        let flushes = Rc::new(Cell::new(0));
        let mut ansi = Ansi::new(Box::new(Counted(flushes.clone())));
        ansi.new_line(0);
        assert_eq!(flushes.get(), 0, "a line at once is not shown alone");
        ansi.flushed = Instant::now() - Duration::from_millis(100);
        ansi.new_line(0);
        assert_eq!(flushes.get(), 1, "a line after a tenth is shown");
        ansi.new_line(0);
        assert_eq!(flushes.get(), 1);
    }
}
