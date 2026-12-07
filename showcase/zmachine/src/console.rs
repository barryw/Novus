//! The console services the interpreter needs that `std` does not provide:
//! single key presses, input with a time limit, and the window size.
//!
//! The AmigaOS half calls `dos.library` directly. It is a stopgap until the
//! Amiga SDK crates exist and is the only unsafe code in the program.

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
    use std::arch::asm;

    unsafe extern "C" {
        /// `DOSBase`, opened by the program's startup code.
        static __amiga_dos_base: u32;
    }

    /// Calls a `dos.library` function by its vector offset with arguments in
    /// the registers the NDK's `dos_lib.fd` assigns.
    macro_rules! dos {
        ($vector:literal $(, $register:tt = $value:expr)*) => {{
            let result: u32;
            // SAFETY: `DOSBase` is valid for the life of the program. Library
            // calls preserve d2-d7/a2-a6, and a6 is restored around the call.
            // Each caller passes arguments that satisfy the function called.
            unsafe {
                asm!(
                    "move.l %a6, -(%sp)",
                    "move.l {base}, %a6",
                    concat!("jsr (", $vector, ", %a6)"),
                    "move.l (%sp)+, %a6",
                    base = in(reg) __amiga_dos_base,
                    $(in($register) $value,)*
                    lateout("d0") result,
                    lateout("d1") _,
                    lateout("a0") _,
                    lateout("a1") _,
                );
            }
            result
        }};
    }

    fn input() -> u32 {
        dos!("-54")
    }

    fn output() -> u32 {
        dos!("-60")
    }

    fn read_byte(file: u32) -> Option<u8> {
        let mut byte = 0u8;
        let count = dos!(
            "-42",
            "d1" = file,
            "d2" = (&raw mut byte) as u32,
            "d3" = 1u32
        );
        (count == 1).then_some(byte)
    }

    fn write(file: u32, bytes: &[u8]) {
        dos!(
            "-48",
            "d1" = file,
            "d2" = bytes.as_ptr() as u32,
            "d3" = bytes.len() as u32
        );
    }

    /// `WaitForChar`: true when a character arrives within `micros`.
    fn wait_for_char(file: u32, micros: u32) -> bool {
        dos!("-204", "d1" = file, "d2" = micros) != 0
    }

    fn is_interactive(file: u32) -> bool {
        dos!("-216", "d1" = file) != 0
    }

    /// `SetMode`: in raw mode the console delivers each key at once and
    /// does not echo it. The mode belongs to the console, not the program,
    /// so whoever turns it on must turn it off before exiting.
    pub fn set_raw(raw: bool) {
        dos!("-426", "d1" = input(), "d2" = raw as u32);
    }

    /// True when both input and output are a console window.
    pub fn interactive() -> bool {
        is_interactive(input()) && is_interactive(output())
    }

    /// Rows and columns of the console window, from its Window Bounds
    /// Report. `None` if the console does not answer. Needs raw mode.
    pub fn size() -> Option<(usize, usize)> {
        let file = input();
        write(output(), b"\x9b0 q");
        let mut reply = Vec::new();
        while reply.len() < 32 && wait_for_char(file, 500_000) {
            match read_byte(file) {
                Some(b'r') | None => break,
                Some(byte) => reply.push(byte),
            }
        }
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
        let file = input();
        loop {
            if tenths != 0 && !wait_for_char(file, tenths as u32 * 100_000) {
                break Key::Timeout;
            }
            match read_byte(file) {
                // In raw mode Ctrl-C is a key like any other: treat it as
                // the end of input, which quits.
                None | Some(3) => break Key::Eof,
                // A control sequence: only the cursor keys mean anything here.
                Some(0x9b) => {
                    let last = loop {
                        match read_byte(file) {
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
