//! AmigaOS, through the Amiga SDK's `amiga-sys`: the console window through
//! `dos.library`, and a screen of the program's own through Intuition,
//! `graphics.library` and `timer.device`. Sound through `amiga-core`'s
//! Paula.

mod console;
mod display;
mod speaker;

pub use display::screen;
pub use speaker::speaker;

use crate::host::Console;

pub fn console() -> Box<dyn Console> {
    Box::new(console::RawConsole::new())
}

/// The Amiga character set is ISO 8859-1: one byte per character.
pub fn encode(character: char, bytes: &mut Vec<u8>) {
    bytes.push(u8::try_from(character as u32).unwrap_or(b'?'));
}

pub fn encodable(character: char) -> bool {
    (character as u32) < 256
}

pub fn decode(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| byte as char).collect()
}
