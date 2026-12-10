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

    fn click(&self) -> (usize, usize) {
        self.console.click()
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

    /// A line feed, which on the bottom row scrolls every row. Below an
    /// upper window, which must not scroll (Standard §8.7.3.1), the rows
    /// from `top` scroll by deleting the first of them.
    ///
    /// A long burst of output shows a tenth of a second at a time rather
    /// than all at the next input.
    fn new_line(&mut self, top: usize, row: usize) {
        if top == 0 || row + 1 < self.size.0 {
            self.console.write("\n");
        } else {
            self.goto(top, 0);
            self.control("M");
            self.goto(row, 0);
        }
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

/// The key a control sequence typed at the keyboard stands for: CSI, then
/// `parameters`, then the final byte `last`. The cursor keys (ECMA-48), and
/// F1 to F10 as the Amiga console sends them, `CSI 0~` to `CSI 9~`; shifted
/// keys and the rest are none.
#[cfg_attr(not(target_os = "amigaos"), allow(dead_code))]
pub fn typed_key(parameters: &[u8], last: u8) -> Option<Key> {
    match (parameters, last) {
        ([], b'A') => Some(Key::Char(129)),
        ([], b'B') => Some(Key::Char(130)),
        ([], b'D') => Some(Key::Char(131)),
        ([], b'C') => Some(Key::Char(132)),
        (&[digit @ b'0'..=b'9'], b'~') => Some(Key::Char(133 + u16::from(digit - b'0'))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Ansi, typed_key};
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
        ansi.new_line(0, 23);
        assert_eq!(flushes.get(), 0, "a line at once is not shown alone");
        ansi.flushed = Instant::now() - Duration::from_millis(100);
        ansi.new_line(0, 23);
        assert_eq!(flushes.get(), 1, "a line after a tenth is shown");
        ansi.new_line(0, 23);
        assert_eq!(flushes.get(), 1);
    }

    /// The cursor keys, and F1 to F10 as the Amiga console sends them
    /// (`CSI 0~` to `CSI 9~`), are the Z-machine's 129 to 132 and 133 to
    /// 142 (Standard §3.8.5). Other sequences, shifted keys among them,
    /// are none.
    #[test]
    fn decodes_the_cursor_and_function_keys() {
        assert_eq!(typed_key(b"", b'A'), Some(Key::Char(129)));
        assert_eq!(typed_key(b"", b'B'), Some(Key::Char(130)));
        assert_eq!(typed_key(b"", b'D'), Some(Key::Char(131)));
        assert_eq!(typed_key(b"", b'C'), Some(Key::Char(132)));
        assert_eq!(typed_key(b"0", b'~'), Some(Key::Char(133)), "F1");
        assert_eq!(typed_key(b"3", b'~'), Some(Key::Char(136)), "F4");
        assert_eq!(typed_key(b"9", b'~'), Some(Key::Char(142)), "F10");
        assert_eq!(typed_key(b"10", b'~'), None, "Shift-F1");
        assert_eq!(typed_key(b"?", b'~'), None, "Help");
        assert_eq!(typed_key(b" ", b'A'), None, "Shift-Left");
        assert_eq!(typed_key(b"", b'T'), None, "Shift-Up");
    }
}
