const COLORS: [u16; 8] = [0xf800, 0x07e0, 0x001f, 0xffff, 0x0000, 0xffe0, 0x07ff, 0xf81f];

pub(crate) fn rgb565_row(width: usize, mut write: impl FnMut(u16)) -> bool {
    if width != 720 && width != 768 && width != 832 { return false; }
    for color in COLORS {
        for _ in 0..width / 8 { write(color); }
    }
    true
}

pub(crate) fn indexed_row(mut write: impl FnMut(u16)) {
    for index in 0..8u16 {
        for _ in 0..45 { write(index * 0x0101); }
    }
}

pub(crate) fn pixel_order_row(mut write: impl FnMut(u16)) {
    for _ in 0..360 { write(0x0102); }
}

const RED: u32 = 0x00ff_0000;
const GREEN: u32 = 0x0000_ff00;

pub(crate) fn status_color(status: u8) -> u32 {
    let red = if status & 1 != 0 { RED } else { 0 };
    let green = if status & 2 != 0 { GREEN } else { 0 };
    let blue = if status & 8 != 0 { 0x0000_00ff } else { 0 };
    red | green | blue
}

pub(crate) fn format_palette(format: u16) -> [u32; 8] {
    core::array::from_fn(|index| if format & (1 << index) != 0 { GREEN } else { RED })
}

pub(crate) fn register_palette(registers: [u16; 8]) -> [u32; 8] {
    let expected = [
        (0x0200..=0x023f).contains(&registers[0]),
        registers[1] & 7 == 0,
        registers[2] == 35,
        registers[3] == 1,
        registers[4] == 720,
        registers[5] == 480,
        registers[6] == 720,
        registers[7] & 1 != 0,
    ];
    expected.map(|ok| if ok { GREEN } else { RED })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_match_pal_assembly() {
        for (width, bar) in [(720, 90), (768, 96), (832, 104)] {
            let mut row = [0; 832];
            let mut count = 0;
            assert!(rgb565_row(width, |color| { row[count] = color; count += 1; }));
            assert_eq!(count, width);
            for (index, color) in COLORS.into_iter().enumerate() {
                assert!(row[index * bar..(index + 1) * bar].iter().all(|&pixel| pixel == color));
            }
        }
        assert!(!rgb565_row(0, |_| panic!("invalid layout wrote a pixel")));
        assert!(!rgb565_row(833, |_| panic!("invalid layout wrote a pixel")));
    }

    #[test]
    fn indexed_bars_match_assembly() {
        let mut row = [0; 360];
        let mut count = 0;
        indexed_row(|pair| { row[count] = pair; count += 1; });
        assert_eq!(count, 360);
        for index in 0..8 {
            assert!(row[index * 45..(index + 1) * 45]
                .iter().all(|&pair| pair == index as u16 * 0x0101));
        }
    }

    #[test]
    fn pixel_order_matches_assembly() {
        let mut row = [0; 360];
        let mut count = 0;
        pixel_order_row(|pair| { row[count] = pair; count += 1; });
        assert_eq!(count, 360);
        assert!(row.iter().all(|&pair| pair == 0x0102));
    }

    #[test]
    fn inspection_palettes_match_assembly() {
        assert_eq!(status_color(0), 0);
        assert_eq!(status_color(0x0f), 0x00ff_ffff);
        assert_eq!(status_color(4), 0);
        assert_eq!(format_palette(35), [GREEN, GREEN, RED, RED, RED, GREEN, RED, RED]);
        assert_eq!(register_palette([0x0200, 0, 35, 1, 720, 480, 720, 1]), [GREEN; 8]);
        assert_eq!(register_palette([0x0240, 7, 4, 0, 768, 576, 1440, 0]), [RED; 8]);
    }
}
