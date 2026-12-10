//! A development host: enough to run and test the interpreter. Keys arrive
//! only after Return, time limits are ignored, and there is no screen of
//! the program's own.

use crate::host::{Console, Device, Input, Key, Speaker};
use std::io::{BufRead, Write};

pub fn console() -> Box<dyn Console> {
    Box::new(LineConsole { out: Vec::new() })
}

pub fn screen<R>(
    _columns: usize,
    _colours: bool,
    _mouse: bool,
    _version6: bool,
    _typed: &mut dyn FnMut() -> Vec<Key>,
    _body: impl FnOnce(Box<dyn Device + '_>) -> R,
) -> Result<R, String> {
    Err("--screen needs AmigaOS".into())
}

/// No sound on a development host.
pub fn speaker() -> Option<Box<dyn Speaker>> {
    None
}

pub fn encode(character: char, bytes: &mut Vec<u8>) {
    bytes.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
}

/// UTF-8 has every character.
pub fn encodable(_character: char) -> bool {
    true
}

pub fn decode(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The terminal the program runs in, its lines edited by the terminal.
struct LineConsole {
    /// Bytes not yet written.
    out: Vec<u8>,
}

impl Input for LineConsole {
    fn timed(&self) -> bool {
        false
    }

    /// The first character of the next line; Return for an empty one.
    fn read_key(&mut self, _tenths: u16) -> Key {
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
}

impl Console for LineConsole {
    fn size(&mut self) -> Option<(usize, usize)> {
        let variable = |name| std::env::var(name).ok()?.parse::<usize>().ok();
        Some((variable("LINES")?, variable("COLUMNS")?))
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
