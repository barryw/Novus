pub const WIDTH: usize = 40;
pub const HEIGHT: usize = 12;
pub const PIXELS: usize = WIDTH * HEIGHT;

pub fn original(depth: u8, pixels: &mut [u16; PIXELS]) {
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            pixels[y * WIDTH + x] = if depth == 16 {
                ((x as u32 * 0x137 + y as u32 * 0x521) ^ 0x5a39) as u16
            } else {
                ((x * 7 + y * 13) & 255) as u16
            };
        }
    }
}

pub fn fill(pixels: &mut [u16; PIXELS], depth: u8, left: usize, width: usize, mask: u8) {
    let mask = if depth == 16 { u16::MAX } else { mask as u16 };
    let white = if depth == 16 { u16::MAX } else { 0xb6 };
    for y in 3..8 {
        for x in left..left + width {
            let value = &mut pixels[y * WIDTH + x];
            *value = (*value & !mask) | (white & mask);
        }
    }
}

pub fn invert(pixels: &mut [u16; PIXELS], depth: u8, left: usize, mask: u8) {
    let mask = if depth == 16 { u16::MAX } else { mask as u16 };
    for y in 3..8 {
        for x in left..left + 17 {
            pixels[y * WIDTH + x] ^= mask;
        }
    }
}

pub fn template(
    pixels: &mut [u16; PIXELS], source: &[u8], depth: u8,
    offset: usize, mode: u8, mask: u8,
) {
    let mask = if depth == 16 { u16::MAX } else { mask as u16 };
    let bits = if depth == 16 { u16::MAX } else { 255 };
    let white = if depth == 16 { u16::MAX } else { 0xb6 };
    let black = if depth == 16 { 0 } else { 0x29 };
    for y in 0..5 {
        for x in 0..17 {
            let at = (y + 3) * WIDTH + x + 3;
            let mut on = source[y * 4 + (offset + x) / 8] & (0x80 >> ((offset + x) & 7)) != 0;
            on ^= mode & 4 != 0;
            if !on && mode & 1 == 0 { continue; }
            let value = if mode & 2 != 0 { pixels[at] ^ bits }
                else if on { white } else { black };
            pixels[at] = (pixels[at] & !mask) | (value & mask);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oracle_counts_and_template_source_reuse() {
        let mut pixels = [0; PIXELS];
        original(8, &mut pixels);
        let before = pixels[3 * WIDTH + 3];
        fill(&mut pixels, 8, 3, 17, 0);
        assert_eq!(pixels[3 * WIDTH + 3], before);
        invert(&mut pixels, 8, 3, 255);
        assert_eq!(pixels[3 * WIDTH + 3], before ^ 255);
        let mut source = [0u8; 32];
        for (i, byte) in source.iter_mut().enumerate() { *byte = (i * 73 + 0x35) as u8; }
        original(8, &mut pixels);
        template(&mut pixels, &source, 8, 8, 1, 255);
        let first = pixels[3 * WIDTH + 3];
        source.iter_mut().for_each(|byte| *byte ^= 255);
        original(8, &mut pixels);
        template(&mut pixels, &source, 8, 8, 1, 255);
        assert_ne!(pixels[3 * WIDTH + 3], first);
    }
}
