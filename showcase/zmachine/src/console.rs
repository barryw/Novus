//! The console services the interpreter needs that `std` does not provide:
//! single key presses, input with a time limit, and the window size.
//!
//! The AmigaOS half calls `dos.library` through the Amiga SDK's `amiga-sys`
//! crate.

/// One key press, as a ZSCII code, or the reason there was none.
pub enum Key {
    Char(u16),
    /// Only a console that can time its input reports this.
    #[cfg_attr(not(target_os = "amigaos"), allow(dead_code))]
    Timeout,
    Eof,
}

pub use platform::*;

#[cfg(target_os = "amigaos")]
mod platform {
    use super::Key;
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

    /// In raw mode the console delivers each key at once and does not echo
    /// it. The mode belongs to the console, not the program, so whoever
    /// turns it on must turn it off before exiting.
    pub fn set_raw(raw: bool) {
        DOS.with(|dos| {
            if let Some(input) = dos.Input() {
                dos.SetMode(&input, if raw { ConsoleMode::Raw } else { ConsoleMode::Cooked });
            }
        });
    }

    /// True when both input and output are a console window.
    pub fn interactive() -> bool {
        DOS.with(|dos| {
            matches!((dos.Input(), dos.Output()), (Some(input), Some(output))
                if dos.IsInteractive(&input) && dos.IsInteractive(&output))
        })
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
            let Some(input) = dos.Input() else { return Key::Eof };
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
    use super::Key;
    use std::io::{BufRead, IsTerminal};

    pub fn interactive() -> bool {
        std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
    }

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
