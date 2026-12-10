//! What Rust's standard library provides on every machine here: files,
//! standard input and output, and the clock.

use super::{decode, encode};
use crate::host::{Input, Key, Storage, Stream};
use std::io::{BufRead, Write};

/// Files through `std::fs`.
pub struct Files;

impl Storage for Files {
    fn read(&mut self, name: &str) -> Result<Vec<u8>, String> {
        std::fs::read(name).map_err(|error| error.to_string())
    }

    fn write(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        std::fs::write(name, data).map_err(|error| error.to_string())
    }

    fn append(&mut self, name: &str, text: &str) -> Result<(), String> {
        let mut bytes = Vec::new();
        for character in text.chars() {
            encode(character, &mut bytes);
        }
        std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(name)
            .and_then(|mut file| file.write_all(&bytes))
            .map_err(|error| error.to_string())
    }

    fn read_text(&mut self, name: &str) -> Result<String, String> {
        self.read(name).map(|bytes| decode(&bytes))
    }
}

/// Standard input and output, in the machine's character set.
#[derive(Default)]
pub struct Stdio {
    /// Bytes not yet written.
    out: Vec<u8>,
}

impl Drop for Stdio {
    fn drop(&mut self) {
        self.flush();
    }
}

impl Input for Stdio {
    fn timed(&self) -> bool {
        false
    }

    /// The next byte; a line end counts as Return.
    fn read_key(&mut self, _tenths: u16) -> Key {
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
}

impl Stream for Stdio {
    fn read_line(&mut self) -> Option<String> {
        let mut bytes = Vec::new();
        match std::io::stdin().lock().read_until(b'\n', &mut bytes) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {}
        }
        while matches!(bytes.last(), Some(b'\n' | b'\r')) {
            bytes.pop();
        }
        Some(decode(&bytes))
    }

    fn write(&mut self, text: &str) {
        for character in text.chars() {
            encode(character, &mut self.out);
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
    }
}

/// A seed for random numbers, from the clock.
pub fn entropy() -> u32 {
    let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    clock.map_or(1, |time| time.subsec_nanos() ^ time.as_secs() as u32)
}
