pub const WIDTH: usize = 40;
pub const HEIGHT: usize = 12;
pub const PIXELS: usize = WIDTH * HEIGHT;

pub fn source_pixel(variant: usize, x: usize, y: usize) -> u8 {
    let mut value = 0u8;
    for plane in 0..8 {
        let bit = match variant {
            1 => plane & 1,
            2 if plane % 3 == 0 => 1,
            _ => (((x * 7 + y * 13) ^ 0x5a) >> plane) & 1,
        };
        value |= (bit as u8) << plane;
    }
    value
}

pub fn result(old: u16, source: u8, term: u8, mask: u8, depth: u8,
    pen: impl Fn(u8) -> u16) -> Option<u16> {
    if depth == 16 {
        return Some(match term {
            0 => pen(0),
            3 => pen(source ^ 255),
            5 => old ^ 65535,
            10 => old,
            12 => pen(source),
            15 => pen(255),
            _ => return None,
        });
    }
    if depth != 8 || term > 15 { return None; }
    let mut value = 0u16;
    for plane in 0..8 {
        let shift = (((u16::from(source) >> plane) & 1) << 1) | ((old >> plane) & 1);
        value |= ((u16::from(term) >> shift) & 1) << plane;
    }
    Some((old & !u16::from(mask)) | (value & u16::from(mask)))
}

#[cfg(test)]
mod tests {
    use super::{result, source_pixel};

    #[test]
    fn constant_planes_and_minterms_match_expected_pixels() {
        assert_eq!(source_pixel(1, 3, 2), 0xaa);
        assert_eq!(source_pixel(2, 3, 2), source_pixel(0, 3, 2) | 0x49);
        assert_eq!(result(0x56, 0xa5, 12, 255, 8, |_| 0), Some(0xa5));
        assert_eq!(result(0x56, 0xa5, 12, 0x55, 8, |_| 0), Some(0x07));
        assert_eq!(result(0x1234, 0xa5, 5, 255, 16, |_| 0), Some(0xedcb));
        assert_eq!(result(0, 0xa5, 7, 255, 16, |_| 0), None);
    }
}
