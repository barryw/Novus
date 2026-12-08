//! The console window the program was started in, in raw mode: single keys,
//! input with a time limit, and the window size, which `std` does not
//! provide.

use super::{decode, encode};
use crate::host::{Console, Input, Key};
use amiga_sys::Dos;
use amiga_sys::dos::{ConsoleMode, File};
use std::io::Write;

thread_local! {
    /// `dos.library`, which every AmigaOS since 2.04 provides.
    static DOS: Dos = Dos::open(37).unwrap_or_else(|error| panic!("{error}"));
}

pub struct RawConsole {
    /// Bytes not yet written to the console.
    out: Vec<u8>,
}

impl RawConsole {
    /// Raw for the whole session: left to the console, keys typed ahead of
    /// a prompt would be echoed into the story's text.
    pub fn new() -> RawConsole {
        set_raw(true);
        RawConsole { out: Vec::new() }
    }
}

impl Drop for RawConsole {
    /// The raw mode belongs to the console, not the program, so it is
    /// turned off before the program exits.
    fn drop(&mut self) {
        self.flush();
        set_raw(false);
    }
}

fn read_byte(dos: &Dos, file: &File) -> Option<u8> {
    let mut byte = [0u8];
    matches!(dos.Read(file, &mut byte), Ok(1)).then_some(byte[0])
}

/// In raw mode the console delivers each key at once and does not echo it.
fn set_raw(raw: bool) {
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
}

impl Console for RawConsole {
    /// Rows and columns of the console window, from its Window Bounds
    /// Report. `None` if the console does not answer.
    fn size(&mut self) -> Option<(usize, usize)> {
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
