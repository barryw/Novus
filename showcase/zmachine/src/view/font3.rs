//! Font 3 (Standard §16): the character graphics that Beyond Zork draws its
//! frames, map and arrows in, and Journey its borders.

/// Font 3, the character graphics font, as the Standard's §16 draws it
/// (the Amiga form): characters 32 to 126, eight rows each from the top
/// byte down, the leftmost pixel in a row's top bit.
#[rustfmt::skip]
pub const GLYPHS: [u64; 95] = [
    0x0000000000000000, 0x00002060FE602000, 0x0000080CFE0C0800, 0x0102040810204080,
    0x8040201008040201, 0x0000000000000000, 0x00000000FF000000, 0x000000FF00000000,
    0x0808080808080808, 0x1010101010101010, 0x080808FF00000000, 0x00000000FF080808,
    0x080808080F080808, 0x10101010F0101010, 0x101010101F000000, 0x0000001F10101010,
    0x000000F808080808, 0x08080808F8000000, 0x101010101F204080, 0x8040201F10101010,
    0x010204F808080808, 0x08080808F8040201, 0xFFFFFFFFFFFFFFFF, 0xFFFFFFFFFF000000,
    0x000000FFFFFFFFFF, 0xF8F8F8F8F8F8F8F8, 0x1F1F1F1F1F1F1F1F, 0x080808FFFFFFFFFF,
    0xFFFFFFFFFF080808, 0xF8F8F8F8FFF8F8F8, 0x1F1F1F1FFF1F1F1F, 0x1F1F1F1F1F000000,
    0x0000001F1F1F1F1F, 0x000000F8F8F8F8F8, 0xF8F8F8F8F8000000, 0x1F1F1F1F1F204080,
    0x8040201F1F1F1F1F, 0x010204F8F8F8F8F8, 0xF8F8F8F8F8040201, 0x0100000000000000,
    0x0000000000000001, 0x0000000000000080, 0x8000000000000000, 0xFF00000000000000,
    0x00000000000000FF, 0x8080808080808080, 0x0101010101010101, 0x00FF00000000FF00,
    0x00FF80808080FF00, 0x00FFC0C0C0C0FF00, 0x00FFE0E0E0E0FF00, 0x00FFF0F0F0F0FF00,
    0x00FFF8F8F8F8FF00, 0x00FFFCFCFCFCFF00, 0x00FFFEFEFEFEFF00, 0x00FFFFFFFFFFFF00,
    0x0001010101010100, 0x0080808080808000, 0x8142241818244281, 0x08080808FF080808,
    0x183CDB1818181800, 0x18181818DB3C1800, 0x183CDB18DB3C1800, 0xFF818181818181FF,
    0x3C66060C18001800, 0xC4A890C0A0908000, 0x6050487048506000, 0x1018149250301000,
    0x82C6AA92AAC68200, 0x82C6AA9282828200, 0x94A8D0A0C0808000, 0x8244281028448200,
    0xC2A2D2AA968A8600, 0x1010101010101000, 0x1038549254381000, 0x1010103854929200,
    0x1018141210101000, 0xC6AA92AAC6828200, 0x9050381412101000, 0xC4ACD4A890808000,
    0x80808090A8C48200, 0x4040407844444400, 0x6050485060504800, 0x40444C5464440400,
    0x1038549210101000, 0x6050484444444400, 0x10BA541010101000, 0x6050485060404000,
    0x9254381010101000, 0xE0D0A8949A969200, 0x1028442810284400, 0xE7C324E7E7E7E7FF,
    0xE7E7E7E724C3E7FF, 0xE7C324E724C3E7FF, 0xC399F9F3E7FFE7FF,
];

/// What stands in for a font 3 character where the font cannot be drawn: a
/// line, a corner, a block, an arrow; the runes are their letters.
pub fn stand_in(character: char) -> char {
    const STAND_INS: &str = concat!(
        " <>/\\ --||",      // 32-41: arrows, diagonals, lines
        "++++++++++++",       // 42-53: joins and corners
        "#################",  // 54-70: blocks
        "....-_||",           // 71-78: dots and edges
        "=========",          // 79-87: the bar's steps
        "||X+^v|O?",          // 88-96: edges, a cross, arrows, a box
        "abcdefghijklmnopqrstuvwxyz",
        "*^v|",               // 123-126
    );
    let index = (character as usize).wrapping_sub(32);
    STAND_INS.chars().nth(index).unwrap_or(character)
}

#[cfg(test)]
mod tests {
    #[test]
    fn stands_in_for_every_character() {
        assert!((32..127u8).all(|code| super::stand_in(code as char).is_ascii()));
        // The last of the 95 has its own, so every one has.
        assert_eq!(super::stand_in('\x7e'), '|');
        assert_eq!(super::stand_in('a'), 'a');
        assert_eq!(super::stand_in(')'), '|');
        assert_eq!(super::stand_in('\u{e9}'), '\u{e9}');
    }
}
