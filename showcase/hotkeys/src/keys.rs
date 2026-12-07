//! Raw keys and their names: pure logic, tested on the development machine
//! as well. What a key types is the key map's business and comes from
//! `keymap.library`; this module turns the answers into hotkey descriptions
//! and key strokes.

/// Set in a raw key code when the key goes up.
pub const KEY_UP: u16 = 0x80;

/// `IEQUALIFIER_` bits, as in `devices/inputevent.h`.
pub const SHIFT: u16 = 0x0003;
pub const CONTROL: u16 = 0x0008;
pub const ALT: u16 = 0x0030;
pub const LCOMMAND: u16 = 0x0040;
pub const RCOMMAND: u16 = 0x0080;
pub const NUMERICPAD: u16 = 0x0100;

/// One key press to put in the input stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    pub code: u16,
    pub qualifier: u16,
    /// The dead keys pressed before it: code and qualifier of the previous
    /// key, then of the one before that, as an input event carries them.
    pub dead: [u8; 4],
}

impl Stroke {
    pub fn plain(code: u16, qualifier: u16) -> Self {
        Self { code, qualifier, dead: [0; 4] }
    }

    /// The stroke for one character, from the pairs of code and qualifier
    /// `MapANSI` returns for it: the last pair is the key, those before it
    /// are its dead keys. `None` for no pairs or more than three.
    pub fn from_pairs(pairs: &[u8]) -> Option<Self> {
        let mut pairs = pairs.chunks_exact(2).rev();
        let key = pairs.next()?;
        let mut dead = [0; 4];
        for (slot, pair) in dead.chunks_exact_mut(2).zip(pairs.by_ref()) {
            slot.copy_from_slice(pair);
        }
        pairs.next().is_none().then_some(Self { code: key[0].into(), qualifier: key[1].into(), dead })
    }
}

/// True for the shift, alt, control, Amiga and caps lock keys themselves.
pub fn is_qualifier_key(code: u16) -> bool {
    (0x60..=0x67).contains(&(code & !KEY_UP))
}

/// The name `ParseIX` knows a key without a character by.
pub fn named_key(code: u16) -> Option<&'static str> {
    const F_KEYS: [&str; 10] = ["f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10"];
    Some(match code {
        0x40 => "space",
        0x41 => "backspace",
        0x42 => "tab",
        0x43 => "enter",
        0x44 => "return",
        0x45 => "esc",
        0x46 => "del",
        0x47 => "insert",
        0x48 => "page_up",
        0x4b => "f11",
        0x4c => "up",
        0x4d => "down",
        0x4e => "right",
        0x4f => "left",
        0x50..=0x59 => F_KEYS[usize::from(code - 0x50)],
        0x5f => "help",
        0x70 => "home",
        _ => return None,
    })
}

/// A hotkey description for a key press, such as `ctrl alt t`. `typed` is
/// the character the key types with no shift, alt or control held. `None`
/// for a key with neither a name nor a character. The result is a proposal:
/// `ParseIX` has the last word on what it means.
pub fn describe(code: u16, qualifier: u16, typed: Option<u8>) -> Option<String> {
    let key = match named_key(code) {
        Some(name) => name.to_string(),
        // ParseIX takes a comma for a separator.
        None if typed == Some(b',') => "comma".to_string(),
        None => {
            let typed = typed.filter(|&byte| byte > b' ' && byte != 0x7f && !(0x80..0xa0).contains(&byte))?;
            char::from(typed).to_ascii_lowercase().to_string()
        }
    };
    let words = [(SHIFT, "shift"), (CONTROL, "ctrl"), (ALT, "alt"), (LCOMMAND, "lcommand"), (RCOMMAND, "rcommand"), (NUMERICPAD, "numericpad")];
    let mut description = String::new();
    for (bits, word) in words {
        if qualifier & bits != 0 {
            description.push_str(word);
            description.push(' ');
        }
    }
    description.push_str(&key);
    Some(description)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions() {
        assert_eq!(describe(0x14, 0x0018, Some(b't')).as_deref(), Some("ctrl alt t"));
        assert_eq!(describe(0x14, 0x0001, Some(b'T')).as_deref(), Some("shift t"));
        assert_eq!(describe(0x50, 0x0040, None).as_deref(), Some("lcommand f1"));
        assert_eq!(describe(0x5f, 0x0082, None).as_deref(), Some("shift rcommand help"));
        assert_eq!(describe(0x1d, 0x0108, Some(b'1')).as_deref(), Some("ctrl numericpad 1"));
        assert_eq!(describe(0x38, 0x0020, Some(b',')).as_deref(), Some("alt comma"));
        assert_eq!(describe(0x40, 0, Some(b' ')).as_deref(), Some("space"));
        assert_eq!(describe(0x6b, 0, None), None);
        assert_eq!(describe(0x30, 0, Some(0)), None);
    }

    #[test]
    fn qualifier_keys() {
        assert!(is_qualifier_key(0x60) && is_qualifier_key(0x67) && is_qualifier_key(0x63 | KEY_UP));
        assert!(!is_qualifier_key(0x14) && !is_qualifier_key(0x5f) && !is_qualifier_key(0x68));
    }

    #[test]
    fn strokes() {
        assert_eq!(Stroke::from_pairs(&[0x25, 1]), Some(Stroke { code: 0x25, qualifier: 1, dead: [0; 4] }));
        // e acute on a US key map: alt-f, then e.
        assert_eq!(Stroke::from_pairs(&[0x23, 0x10, 0x12, 0]), Some(Stroke { code: 0x12, qualifier: 0, dead: [0x23, 0x10, 0, 0] }));
        assert_eq!(Stroke::from_pairs(&[1, 2, 3, 4, 5, 6]), Some(Stroke { code: 5, qualifier: 6, dead: [3, 4, 1, 2] }));
        assert_eq!(Stroke::from_pairs(&[]), None);
        assert_eq!(Stroke::from_pairs(&[1, 2, 3, 4, 5, 6, 7, 8]), None);
    }
}
