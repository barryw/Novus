pub(crate) const WORDS: usize = 64;
pub(crate) const ID: u16 = 0x4350;
pub(crate) const BUSY: u16 = 1;
pub(crate) const BEGUN: u16 = 2;
pub(crate) const VALID: u16 = 4;
pub(crate) const ERROR: u16 = 8;
pub(crate) const RESET: u16 = 16;

pub(crate) fn version(id: u16, version: u16, words: u16) -> Option<u16> {
    (id == ID && words as usize == WORDS && matches!(version, 0x0101 | 0x0102))
        .then_some(version)
}

pub(crate) fn marker_ready(marker: u16, status: u16) -> bool {
    let expected = if marker == 1 { BEGUN } else { VALID };
    status & (BUSY | ERROR | RESET) == 0 && status & expected != 0
}

pub(crate) fn can_clear(status: u16) -> bool {
    status & (BUSY | RESET) == 0 && (status & BEGUN == 0 || status & VALID != 0)
}

pub(crate) fn can_begin(status: u16) -> bool {
    can_clear(status) && status & ERROR == 0
}

pub(crate) fn coherent(before: (u32, u32), after: (u32, u32), status: u16) -> bool {
    before == after && marker_ready(2, status)
}

pub(crate) fn crc32(words: &[u32; WORDS]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for word in words {
        for byte in word.to_be_bytes() {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ if crc & 1 != 0 { 0xedb8_8320 } else { 0 };
            }
        }
    }
    crc ^ 0xffff_ffff
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_contract_matches_c() {
        assert_eq!(version(ID, 0x0101, 64), Some(0x0101));
        assert_eq!(version(ID, 0x0102, 64), Some(0x0102));
        assert_eq!(version(0, 0x0101, 64), None);
        assert_eq!(version(ID, 0x0103, 64), None);
        assert_eq!(version(ID, 0x0101, 63), None);
        assert!(marker_ready(1, BEGUN));
        assert!(marker_ready(2, VALID));
        assert!(!marker_ready(2, VALID | BUSY));
        assert!(!marker_ready(2, VALID | RESET));
        assert!(can_clear(ERROR | VALID) && !can_clear(ERROR | BEGUN));
        assert!(!can_clear(BUSY | VALID) && !can_clear(RESET));
        assert!(can_begin(0) && can_begin(BEGUN | VALID));
        for status in [BEGUN, BUSY, RESET, ERROR] { assert!(!can_begin(status)); }
        assert!(!coherent((1, 2), (1, 2), BEGUN));
        assert!(coherent((1, 2), (1, 2), VALID));
        assert!(!coherent((1, 2), (1, 3), VALID));
        assert!(!coherent((1, 2), (2, 2), VALID));
        assert!(!coherent((1, 2), (1, 2), VALID | ERROR));
        assert_eq!(crc32(&core::array::from_fn(|i| i as u32)), 0x1a3f_4d0e);
    }
}
