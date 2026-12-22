//! Source span required by graphics.library's word-oriented BltTemplate.

pub(crate) fn required_bytes(bit: u8, pitch: u16, width: u16, height: u16) -> Option<usize> {
    if bit > 15 || width == 0 || height == 0 || pitch == 0 || pitch & 1 != 0 {
        return None;
    }
    let row = (usize::from(bit) + usize::from(width)).checked_add(15)? / 16 * 2;
    if usize::from(pitch) < row || pitch > i16::MAX as u16 {
        return None;
    }
    usize::from(height - 1).checked_mul(usize::from(pitch))?.checked_add(row)
}

#[cfg(test)]
mod tests {
    use super::required_bytes;
    #[test]
    fn template_span_includes_last_fetched_word() {
        assert_eq!(required_bytes(0, 2, 16, 1), Some(2));
        assert_eq!(required_bytes(8, 4, 17, 5), Some(20));
        assert_eq!(required_bytes(15, 4, 17, 5), Some(20));
        assert_eq!(required_bytes(8, 2, 17, 5), None);
        assert_eq!(required_bytes(16, 4, 17, 5), None);
        assert_eq!(required_bytes(0, 3, 8, 1), None);
        assert_eq!(required_bytes(0, 4, 0, 1), None);
        assert_eq!(required_bytes(0, 4, 8, 0), None);
    }

}
