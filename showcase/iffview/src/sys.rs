//! The libraries the program uses, opened once.

use amiga_sys::{Asl, Datatypes, Dos, Exec, Gadtools, Graphics, Iffparse, Intuition, OpenError, Utility, graphics};

/// The open libraries. Those in ROM are required; those on disk are used
/// when they are there.
pub struct Libs {
    pub exec: Exec,
    pub dos: Dos,
    pub gfx: Graphics,
    pub intuition: Intuition,
    pub gadtools: Gadtools,
    pub utility: Utility,
    pub iffparse: Option<Iffparse>,
    pub asl: Option<Asl>,
    pub datatypes: Option<Datatypes>,
}

impl Libs {
    pub fn open() -> Result<Libs, OpenError> {
        Ok(Libs {
            exec: Exec::open(37)?,
            dos: Dos::open(37)?,
            gfx: Graphics::open(37)?,
            intuition: Intuition::open(37)?,
            gadtools: Gadtools::open(37)?,
            utility: Utility::open(37)?,
            iffparse: Iffparse::open(37).ok(),
            asl: Asl::open(37).ok(),
            // Data types came with AmigaOS 3.0.
            datatypes: Datatypes::open(39).ok(),
        })
    }
}

/// The libraries, borrowed, with the version levels the program asks for:
/// what every part of it is handed.
#[derive(Clone, Copy)]
pub struct Sys<'a> {
    pub exec: &'a Exec,
    pub dos: &'a Dos,
    pub gfx: &'a Graphics,
    /// The vectors graphics.library has from version 39 on, if it is that new.
    pub gfx39: Option<&'a graphics::V39<'a>>,
    pub intuition: &'a Intuition,
    pub gadtools: &'a Gadtools,
    pub utility: &'a Utility,
    pub iffparse: Option<&'a Iffparse>,
    pub asl: Option<&'a Asl>,
    pub datatypes: Option<&'a Datatypes>,
}

impl<'a> Sys<'a> {
    pub fn new(libs: &'a Libs, gfx39: Option<&'a graphics::V39<'a>>) -> Sys<'a> {
        Sys {
            exec: &libs.exec,
            dos: &libs.dos,
            gfx: &libs.gfx,
            gfx39,
            intuition: &libs.intuition,
            gadtools: &libs.gadtools,
            utility: &libs.utility,
            iffparse: libs.iffparse.as_ref(),
            asl: libs.asl.as_ref(),
            datatypes: libs.datatypes.as_ref(),
        }
    }

    /// True once the user has pressed Ctrl-C; the signal is cleared.
    pub fn interrupted(&self) -> bool {
        self.dos.CheckSignal(amiga_sys::types::SIGBREAKF_CTRL_C as i32) != 0
    }

    /// The text AmigaDOS has for an error code.
    pub fn fault(&self, code: i32) -> String {
        let mut buffer = [0u8; 96];
        let length = self.dos.Fault(code, c"", &mut buffer);
        // With an empty header the message starts with the separator.
        let text = String::from_utf8_lossy(&buffer[..length]);
        let text = text.trim_start_matches([':', ' ']).trim_end_matches('\0');
        if text.is_empty() { format!("error {code}") } else { text.to_string() }
    }
}
