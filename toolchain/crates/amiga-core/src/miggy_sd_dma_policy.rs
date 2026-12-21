// SPDX-License-Identifier: GPL-2.0-only
//! Pure address checks for Miggy1200's Chip/SDRAM DMA windows.

const SDRAM_BYTES: usize = 25 * 1024 * 1024;

pub(crate) fn direct_address_ok(physical: usize, dma_length: usize, bytes: usize) -> bool {
    // The controller drops the high address bits. Never turn some other
    // Fast expansion board's RAM into an alias of the onboard SDRAM.
    let Some(offset) = physical.checked_sub(0x4000_0000) else {
        return false;
    };
    bytes != 0
        && dma_length >= bytes
        && offset & 1 == 0
        && bytes <= SDRAM_BYTES
        && offset <= SDRAM_BYTES - bytes
}

pub(crate) fn chip_address_ok(physical: usize, dma_length: usize, bytes: usize) -> bool {
    physical != 0
        && bytes != 0
        && dma_length >= bytes
        && physical & 1 == 0
        && physical < 2 * 1024 * 1024
        && bytes <= 2 * 1024 * 1024 - physical
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_windows_and_contiguous_length() {
        assert!(direct_address_ok(0x4000_0000, 65_536, 65_536));
        assert!(direct_address_ok(0x418f_fe00, 512, 512));
        assert!(!direct_address_ok(0x4190_0000, 512, 512));
        assert!(!direct_address_ok(0x4000_0001, 512, 512));
        assert!(!direct_address_ok(0x4000_0000, 511, 512));
        assert!(!direct_address_ok(0x8000_0000, 512, 512));
        assert!(!direct_address_ok(0x418f_fe00, 1024, 1024));
        assert!(chip_address_ok(0x1f_f000, 4096, 4096));
        assert!(!chip_address_ok(0, 512, 512));
        assert!(!chip_address_ok(0x1f_f001, 4096, 4096));
        assert!(!chip_address_ok(0x1f_f000, 4095, 4096));
    }
}
