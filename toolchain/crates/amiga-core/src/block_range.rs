// SPDX-License-Identifier: GPL-2.0-only
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BlockRangeError {
    Length,
    Address,
}

pub(crate) fn block_read_range(
    high: u32,
    low: u32,
    length: u32,
    sector_bytes: u32,
    total_sectors: u32,
    is_64: bool,
) -> Result<u32, BlockRangeError> {
    if sector_bytes == 0 || length == 0 || length % sector_bytes != 0 {
        return Err(BlockRangeError::Length);
    }
    let offset = (u64::from(if is_64 { high } else { 0 }) << 32) | u64::from(low);
    if offset % u64::from(sector_bytes) != 0 {
        return Err(BlockRangeError::Address);
    }
    if !is_64 && offset + u64::from(length) > (1u64 << 32) {
        return Err(BlockRangeError::Address);
    }
    let first = offset / u64::from(sector_bytes);
    let count = u64::from(length / sector_bytes);
    if first >= u64::from(total_sectors) || count > u64::from(total_sectors) - first {
        return Err(BlockRangeError::Address);
    }
    Ok(first as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alignment_wrap_media_end_and_td64() {
        assert_eq!(
            block_read_range(0, 0, 0, 512, 8, false),
            Err(BlockRangeError::Length)
        );
        assert_eq!(
            block_read_range(0, 0, 513, 512, 8, false),
            Err(BlockRangeError::Length)
        );
        assert_eq!(
            block_read_range(0, 1, 512, 512, 8, false),
            Err(BlockRangeError::Address)
        );
        assert_eq!(
            block_read_range(0, u32::MAX - 511, 1024, 512, u32::MAX, false),
            Err(BlockRangeError::Address)
        );
        assert_eq!(
            block_read_range(0, 7 * 512, 1024, 512, 8, false),
            Err(BlockRangeError::Address)
        );
        assert_eq!(
            block_read_range(1, 0, 512, 512, 8_388_610, true),
            Ok(8_388_608)
        );
    }
}
