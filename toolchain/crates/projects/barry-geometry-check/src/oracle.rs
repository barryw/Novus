// Scalar diagnostic reference ported from GeometryOracle.h. Pattern phase is
// relative to RastPort (0,0); tested line slopes avoid half-pixel ties.

pub const COLS: usize = 72;
pub const ROWS: usize = 72;
pub const ORIGIN_X: usize = 16;
pub const ORIGIN_Y: usize = 32;

pub fn pixel(old: u16, on: bool, mode: u8, mask: u16, bits: u16, fg: u16, bg: u16) -> u16 {
    let on = on ^ (mode & 4 != 0);
    if !on && mode & 1 == 0 {
        return old;
    }
    let value = if mode & 2 != 0 { old ^ bits } else if on { fg } else { bg };
    (old & !mask) | (value & mask)
}

pub fn pattern(
    pixels: &mut [u16], left: usize, top: usize, width: usize, height: usize,
    words: &[u16], size: u8, mode: u8, mask: u16, bits: u16, fg: u16, bg: u16,
) -> bool {
    if pixels.len() != COLS * ROWS || size > 7 || words.len() < (1usize << size)
        || width == 0 || height == 0 || left >= COLS || top >= ROWS
        || width > COLS - left || height > ROWS - top
    {
        return false;
    }
    for y in top..top + height {
        for x in left..left + width {
            let word = words[(ORIGIN_Y + y) & ((1usize << size) - 1)];
            let on = word >> (15 - ((ORIGIN_X + x) & 15)) & 1 != 0;
            let at = y * COLS + x;
            pixels[at] = pixel(pixels[at], on, mode, mask, bits, fg, bg);
        }
    }
    true
}

pub fn line(
    pixels: &mut [u16], x0: i32, y0: i32, x1: i32, y1: i32,
    words: u16, mode: u8, mask: u16, bits: u16, fg: u16, bg: u16,
) -> bool {
    if pixels.len() != COLS * ROWS || x0 < 0 || y0 < 0 || x1 < 0 || y1 < 0
        || x0 >= COLS as i32 || x1 >= COLS as i32
        || y0 >= ROWS as i32 || y1 >= ROWS as i32
    {
        return false;
    }
    let dx = x1.abs_diff(x0) as usize;
    let dy = y1.abs_diff(y0) as usize;
    let major = dx.max(dy);
    if major != 0 && major & 1 == 0 && dx != 0 && dy != 0 && dx != dy {
        return false;
    }
    let sx = if x1 < x0 { -1 } else { 1 };
    let sy = if y1 < y0 { -1 } else { 1 };
    for step in 0..=major {
        let xstep = if major == 0 { 0 } else { (2 * step * dx + major) / (2 * major) };
        let ystep = if major == 0 { 0 } else { (2 * step * dy + major) / (2 * major) };
        let x = (x0 + sx * xstep as i32) as usize;
        let y = (y0 + sy * ystep as i32) as usize;
        let on = words >> (15 - (step & 15)) & 1 != 0;
        let at = y * COLS + x;
        pixels[at] = pixel(pixels[at], on, mode, mask, bits, fg, bg);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_modes_and_mask_match_reference_contract() {
        assert_eq!(pixel(0x1234, false, 0, 0xffff, 0xffff, 0xabcd, 0x5678), 0x1234);
        assert_eq!(pixel(0x1234, false, 1, 0x00ff, 0xffff, 0xabcd, 0x5678), 0x1278);
        assert_eq!(pixel(0x1234, true, 2, 0x00ff, 0xffff, 0xabcd, 0x5678), 0x12cb);
        assert_eq!(pixel(0x1234, false, 4, 0xffff, 0xffff, 0xabcd, 0x5678), 0xabcd);
    }

    #[test]
    fn pattern_uses_absolute_screen_phase_and_line_uses_first_dot() {
        let mut pixels = [0u16; COLS * ROWS];
        assert!(pattern(&mut pixels, 3, 3, 1, 1, &[0x1000], 0, 0, 255, 255, 0xb6, 0x29));
        assert_eq!(pixels[3 * COLS + 3], 0xb6); // absolute x=19, bit 12
        assert!(line(&mut pixels, 36, 36, 38, 36, 0x8000, 0, 255, 255, 0xb6, 0x29));
        assert_eq!(pixels[36 * COLS + 36], 0xb6);
        assert_eq!(pixels[36 * COLS + 37], 0);
        assert!(!line(&mut pixels, 36, 36, 38, 37, 0xffff, 0, 255, 255, 1, 0));
    }

    #[test]
    fn full_case_matrix_matches_original_c_oracle_hashes() {
        fn prepare(pixels: &mut [u16], bits: u16) {
            for (n, pixel) in pixels.iter_mut().enumerate() {
                *pixel = ((n as u32 * 0x137 + 0x5a39) & bits as u32) as u16;
            }
        }
        const MODES: [u8; 6] = [0, 1, 2, 4, 5, 6];
        const MASKS: [u16; 4] = [0, 1, 0x55, 255];
        const POSITIONS: [(usize, usize); 4] = [(3, 3), (4, 4), (10, 6), (18, 10)];
        const ENDS: [(i32, i32); 17] = [
            (31, 7), (7, 31), (-7, 31), (-31, 7), (-31, -7), (-7, -31),
            (7, -31), (31, -7), (31, 0), (0, 31), (-31, 0), (0, -31),
            (31, 31), (-31, 31), (-31, -31), (31, -31), (0, 0),
        ];
        let words: [u16; 8] = core::array::from_fn(|n| 0xa35c ^ (0x1749 * n as u16));
        let mut pixels = [0u16; COLS * ROWS];
        for (depth, expected_hash) in [(8, 0xd9aa_abd6), (16, 0x7390_fb9b)] {
            let bits = if depth == 8 { 255 } else { 65535 };
            let fg = if depth == 8 { 0xb6 } else { 65535 };
            let bg = if depth == 8 { 0x29 } else { 0 };
            let mut hash = 2_166_136_261u32;
            let mut cases = (0, 0);
            let mut hash_pixels = |pixels: &[u16]| {
                for &pixel in pixels {
                    hash = (hash ^ u32::from(pixel)).wrapping_mul(16_777_619);
                }
            };
            prepare(&mut pixels, bits);
            hash_pixels(&pixels);
            for size in 0..4 {
                for &(left, top) in &POSITIONS {
                    for &mode in &MODES {
                        for &mask in if depth == 8 { &MASKS[..] } else { &MASKS[..1] } {
                            prepare(&mut pixels, bits);
                            assert!(pattern(&mut pixels, left, top, 35, 19, &words, size,
                                mode, if depth == 8 { mask } else { 65535 }, bits, fg, bg));
                            hash_pixels(&pixels);
                            cases.0 += 1;
                        }
                    }
                }
            }
            for &(dx, dy) in &ENDS {
                for &line_pattern in &[0, 0xffff, 0xa35c] {
                    for &mode in &MODES {
                        for &mask in if depth == 8 { &MASKS[..] } else { &MASKS[..1] } {
                            prepare(&mut pixels, bits);
                            assert!(line(&mut pixels, 36, 36, 36 + dx, 36 + dy, line_pattern,
                                mode, if depth == 8 { mask } else { 65535 }, bits, fg, bg));
                            hash_pixels(&pixels);
                            cases.1 += 1;
                        }
                    }
                }
            }
            assert_eq!(cases, if depth == 8 { (384, 1224) } else { (96, 306) });
            assert_eq!(hash, expected_hash);
        }
    }
}
