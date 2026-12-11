//! The console window the program was started in, in raw mode: single keys,
//! input with a time limit, and the window size, which `std` does not
//! provide.

use super::{decode, encode};
use crate::host::{Console, Input, Key};
use crate::view::ansi::typed_key;
use amiga_sys::Dos;
use amiga_sys::dos::{File, RawMode};
use std::collections::VecDeque;
use std::io::Write;

thread_local! {
    /// `dos.library`, which every AmigaOS since 2.04 provides. Open for the
    /// whole run: the console's raw mode borrows it.
    // shortcut: one handle per thread closes at process exit; add an owned mode API if sessions need early close.
    static DOS: &'static Dos = Box::leak(Box::new(Dos::open(37).unwrap_or_else(|error| panic!("{error}"))));
}

pub struct RawConsole {
    /// Bytes not yet written to the console.
    out: Vec<u8>,
    /// Bytes typed that arrived while waiting for something else.
    typed: VecDeque<u8>,
    /// The console in raw mode, which belongs to the console, not the
    /// program: it is set cooked again when this is dropped, or when the
    /// program ends however it ends.
    _raw: Option<RawMode<'static>>,
}

impl RawConsole {
    /// Raw for the whole session: left to the console, keys typed ahead of
    /// a prompt would be echoed into the story's text. In raw mode the
    /// console delivers each key at once and does not echo it.
    pub fn new() -> RawConsole {
        let raw = DOS.with(|dos| {
            let dos: &'static Dos = *dos;
            dos.Input().and_then(|input| dos.SetMode(input).ok())
        });
        RawConsole {
            out: Vec::new(),
            typed: VecDeque::new(),
            _raw: raw,
        }
    }

    /// The next byte, typed ahead or from the console.
    fn byte(&mut self, dos: &Dos, file: &File) -> Option<u8> {
        self.typed.pop_front().or_else(|| read_byte(dos, file))
    }

    /// True if a byte arrives within `micros` microseconds.
    fn waiting(&self, dos: &Dos, file: &File, micros: u32) -> bool {
        !self.typed.is_empty() || dos.WaitForChar(file, micros)
    }
}

impl Drop for RawConsole {
    /// Writes what is left before the console is set cooked again.
    fn drop(&mut self) {
        self.flush();
    }
}

fn read_byte(dos: &Dos, file: &File) -> Option<u8> {
    let mut byte = [0u8];
    matches!(dos.Read(file, &mut byte), Ok(1)).then_some(byte[0])
}

impl Input for RawConsole {
    fn timed(&self) -> bool {
        true
    }

    /// Waits for one key. `tenths` limits the wait, in tenths of a second;
    /// zero waits for ever.
    fn read_key(&mut self, tenths: u16) -> Key {
        DOS.with(|dos| {
            let Some(input) = dos.Input() else {
                return Key::Eof;
            };
            loop {
                if tenths != 0 && !self.waiting(dos, &input, tenths as u32 * 100_000) {
                    break Key::Timeout;
                }
                match self.byte(dos, &input) {
                    // In raw mode Ctrl-C is a key like any other: treat it as
                    // the end of input, which quits.
                    None | Some(3) => break Key::Eof,
                    // A control sequence: the cursor and function keys.
                    Some(0x9b) => {
                        let mut parameters = Vec::new();
                        let last = loop {
                            match self.byte(dos, &input) {
                                Some(byte @ 0x40..=0x7e) => break Some(byte),
                                Some(byte) => parameters.push(byte),
                                None => break None,
                            }
                        };
                        match last {
                            Some(last) => {
                                if let Some(key) = typed_key(&parameters, last) {
                                    break key;
                                }
                            }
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
}

impl Console for RawConsole {
    /// Rows and columns of the console window, from its Window Bounds
    /// Report. `None` if the console does not answer. Keys typed ahead of
    /// the report are kept for `read_key`.
    fn size(&mut self) -> Option<(usize, usize)> {
        let reply = DOS.with(|dos| {
            let (input, output) = (dos.Input()?, dos.Output()?);
            dos.Write(&output, b"\x9b0 q").ok()?;
            // The report is the first control sequence ending in 'r'; the
            // keys typed before it stay typed.
            let mut reply: Option<Vec<u8>> = None;
            while reply.as_ref().is_none_or(|reply| reply.len() < 32)
                && dos.WaitForChar(&input, 500_000)
            {
                match (read_byte(dos, &input), &mut reply) {
                    (None, _) => break,
                    (Some(0x9b), None) => reply = Some(Vec::new()),
                    (Some(byte), None) => self.typed.push_back(byte),
                    (Some(b'r'), Some(_)) => break,
                    // A sequence that ends otherwise is a key, such as a
                    // cursor key, typed ahead.
                    (Some(byte @ 0x40..=0x7e), Some(sequence)) => {
                        self.typed.push_back(0x9b);
                        self.typed.extend(sequence.drain(..));
                        self.typed.push_back(byte);
                        reply = None;
                    }
                    (Some(byte), Some(reply)) => reply.push(byte),
                }
            }
            reply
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

    fn write(&mut self, text: &str) {
        for character in text.chars() {
            encode(character, &mut self.out);
        }
    }

    fn flush(&mut self) {
        let mut stdout = std::io::stdout().lock();
        // Nothing useful can be done if the console has gone away.
        let _ = stdout.write_all(&self.out);
        let _ = stdout.flush();
        self.out.clear();
    }
}
