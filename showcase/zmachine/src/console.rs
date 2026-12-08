//! The console window as a [`Terminal`]: control sequences out, key presses
//! in, with the services `std` does not provide: single keys, input with a
//! time limit, and the window size.
//!
//! The AmigaOS half calls `dos.library` through the Amiga SDK's `amiga-sys`
//! crate.

use crate::screen::{Attr, BOLD, ITALIC, Key, REVERSE, Terminal};
use std::io::Write;

use platform::{RAW_KEYS, read_key, set_raw, size};
pub use platform::{decode, encode};

pub struct Console {
    /// Bytes not yet written to the console.
    out: Vec<u8>,
    size: (usize, usize),
    /// The style the console is drawing in.
    style: u16,
}

impl Console {
    pub fn new() -> Console {
        // Raw for the whole session: left to the console, keys typed ahead
        // of a prompt would be echoed into the story's text.
        set_raw(true);
        Console {
            out: Vec::new(),
            size: size().unwrap_or((24, 80)),
            style: 0,
        }
    }

    fn control(&mut self, sequence: &str) {
        self.out.extend_from_slice(b"\x1b[");
        self.out.extend_from_slice(sequence.as_bytes());
    }
}

impl Drop for Console {
    /// The raw mode belongs to the console, not the program, so it is
    /// turned off before the program exits.
    fn drop(&mut self) {
        self.flush();
        set_raw(false);
    }
}

impl Terminal for Console {
    fn size(&self) -> (usize, usize) {
        self.size
    }

    fn timed(&self) -> bool {
        RAW_KEYS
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
        for character in text.chars() {
            encode(character, &mut self.out);
        }
    }

    fn goto(&mut self, row: usize, column: usize) {
        self.control(&format!("{};{}H", row + 1, column + 1));
    }

    /// ponytail: the console scrolls all its rows, the upper window's too;
    /// the text model paints that again before the next input.
    fn new_line(&mut self, _top: usize) {
        self.out.push(b'\n');
    }

    fn erase_line(&mut self) {
        self.control("K");
    }

    fn clear(&mut self) {
        self.control("H");
        self.control("J");
    }

    fn read_key(&mut self, tenths: u16) -> Key {
        self.flush();
        read_key(tenths)
    }

    fn flush(&mut self) {
        let mut stdout = std::io::stdout().lock();
        // Nothing useful can be done if the console has gone away.
        let _ = stdout.write_all(&self.out);
        let _ = stdout.flush();
        self.out.clear();
    }
}

#[cfg(target_os = "amigaos")]
mod platform {
    use crate::screen::Key;
    use amiga_sys::Dos;
    use amiga_sys::dos::{ConsoleMode, File};

    thread_local! {
        /// `dos.library`, which every AmigaOS since 2.04 provides.
        static DOS: Dos = Dos::open(37).expect("dos.library is always present");
    }

    fn read_byte(dos: &Dos, file: &File) -> Option<u8> {
        let mut byte = [0u8];
        matches!(dos.Read(file, &mut byte), Ok(1)).then_some(byte[0])
    }

    /// In raw mode the console delivers each key at once and does not echo it.
    pub fn set_raw(raw: bool) {
        DOS.with(|dos| {
            if let Some(input) = dos.Input() {
                dos.SetMode(
                    &input,
                    if raw {
                        ConsoleMode::Raw
                    } else {
                        ConsoleMode::Cooked
                    },
                );
            }
        });
    }

    /// Rows and columns of the console window, from its Window Bounds
    /// Report. `None` if the console does not answer. Needs raw mode.
    pub fn size() -> Option<(usize, usize)> {
        let reply = DOS.with(|dos| {
            let (input, output) = (dos.Input()?, dos.Output()?);
            dos.Write(&output, b"\x9b0 q").ok()?;
            let mut reply = Vec::new();
            while reply.len() < 32 && dos.WaitForChar(&input, 500_000) {
                match read_byte(dos, &input) {
                    Some(b'r') | None => break,
                    Some(byte) => reply.push(byte),
                }
            }
            Some(reply)
        })?;
        // The report is CSI 1;1;<rows>;<columns> r.
        let text = String::from_utf8_lossy(&reply);
        let mut numbers = text
            .trim_start_matches(|c: char| !c.is_ascii_digit())
            .split(';')
            .map(|field| field.trim().parse::<usize>().ok());
        let (_, _, rows, columns) = (
            numbers.next()?,
            numbers.next()?,
            numbers.next()??,
            numbers.next()??,
        );
        (rows >= 4 && columns >= 20).then_some((rows, columns))
    }

    /// Waits for one key. `tenths` limits the wait, in tenths of a second;
    /// zero waits for ever. Needs raw mode.
    pub fn read_key(tenths: u16) -> Key {
        DOS.with(|dos| {
            let Some(input) = dos.Input() else {
                return Key::Eof;
            };
            loop {
                if tenths != 0 && !dos.WaitForChar(&input, tenths as u32 * 100_000) {
                    break Key::Timeout;
                }
                match read_byte(dos, &input) {
                    // In raw mode Ctrl-C is a key like any other: treat it as
                    // the end of input, which quits.
                    None | Some(3) => break Key::Eof,
                    // A control sequence: only the cursor keys mean anything here.
                    Some(0x9b) => {
                        let last = loop {
                            match read_byte(dos, &input) {
                                Some(byte @ 0x40..=0x7e) => break Some(byte),
                                Some(_) => {}
                                None => break None,
                            }
                        };
                        match last {
                            Some(b'A') => break Key::Char(129),
                            Some(b'B') => break Key::Char(130),
                            Some(b'D') => break Key::Char(131),
                            Some(b'C') => break Key::Char(132),
                            Some(_) => {}
                            None => break Key::Eof,
                        }
                    }
                    Some(127) => break Key::Char(8),
                    Some(byte) => {
                        break Key::Char(decode(&[byte]).chars().next().map_or(0, |c| c as u16));
                    }
                }
            }
        })
    }

    /// True when the console has a raw mode: keys arrive one at a time,
    /// unechoed, and can be read with a time limit.
    pub const RAW_KEYS: bool = true;

    /// The Amiga character set is ISO 8859-1: one byte per character.
    pub fn encode(character: char, bytes: &mut Vec<u8>) {
        bytes.push(u8::try_from(character as u32).unwrap_or(b'?'));
    }

    pub fn decode(bytes: &[u8]) -> String {
        bytes.iter().map(|&byte| byte as char).collect()
    }
}

#[cfg(not(target_os = "amigaos"))]
mod platform {
    //! Enough to run and test the interpreter on a development machine.
    //! Keys arrive only after Return, and time limits are ignored.
    use crate::screen::Key;
    use std::io::BufRead;

    pub fn size() -> Option<(usize, usize)> {
        let variable = |name| std::env::var(name).ok()?.parse::<usize>().ok();
        Some((variable("LINES")?, variable("COLUMNS")?))
    }

    pub fn read_key(_tenths: u16) -> Key {
        let mut line = String::new();
        match std::io::stdin().lock().read_line(&mut line) {
            Ok(0) | Err(_) => Key::Eof,
            Ok(_) => Key::Char(
                line.trim_end_matches(['\r', '\n'])
                    .chars()
                    .next()
                    .map_or(13, |c| c as u16),
            ),
        }
    }

    pub const RAW_KEYS: bool = false;

    pub fn set_raw(_raw: bool) {}

    pub fn encode(character: char, bytes: &mut Vec<u8>) {
        bytes.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
    }

    pub fn decode(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }
}
