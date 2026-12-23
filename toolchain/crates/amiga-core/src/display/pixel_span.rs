/// Check first and last byte of every addressed row. Pixel stride is
/// nonnegative; a negative row pitch puts the lowest row address last.
pub(crate) fn source_fits(
    len: usize,
    start: usize,
    source: (u16, u16),
    size: (u16, u16),
    stride: u16,
    pitch: i32,
    bytes: usize,
) -> bool {
    if start >= len || size.0 == 0 || size.1 == 0 {
        return false;
    }
    let first_row = i64::from(source.1) * i64::from(pitch);
    let last_row = first_row + i64::from(size.1 - 1) * i64::from(pitch);
    let left = i64::from(source.0) * i64::from(stride);
    let right = left + i64::from(size.0 - 1) * i64::from(stride);
    let low = first_row.min(last_row) + left;
    let high = first_row.max(last_row) + right + bytes as i64;
    low >= -(start as i64) && high <= (len - start) as i64
}

#[cfg(test)]
mod tests {
    use super::source_fits;
    #[test]
    fn covers_first_and_last_pixel_in_both_directions() {
        for (start, pitch) in [(0, 4), (4, -4)] {
            assert!(source_fits(8, start, (0, 0), (2, 2), 2, pitch, 2));
            assert!(!source_fits(7, start, (0, 0), (2, 2), 2, pitch, 2));
        }
        assert!(!source_fits(8, 3, (0, 0), (2, 2), 2, -4, 2));
        assert!(source_fits(1, 0, (1, 1), (16, 4), 0, 0, 1));
        assert!(!source_fits(8, 8, (0, 1), (1, 1), 1, -4, 1));
    }

    #[test]
    fn matches_individual_pixel_bounds() {
        for start in 0..=16 {
            for pitch in [-8, -3, 0, 3, 8] {
                for stride in [0, 1, 3] {
                    let all_inside = start < 16
                        && (1..4).all(|y| {
                            (1..3).all(|x| {
                                let offset = start as i32 + y * pitch + x * i32::from(stride);
                                (0..=14).contains(&offset)
                            })
                        });
                    assert_eq!(
                        source_fits(16, start, (1, 1), (2, 3), stride, pitch, 2),
                        all_inside
                    );
                }
            }
        }
    }
}
