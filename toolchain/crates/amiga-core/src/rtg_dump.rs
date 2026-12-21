//! Bounds and file header for the Miggy1200 RTG framebuffer diagnostic.

pub(crate) struct Layout {
    pub start: u32,
    pub length: u32,
    pub header: [u8; 26],
}

pub(crate) fn layout(registers: [u16; 9]) -> Option<Layout> {
    if registers[7] != 0x8322 {
        return None;
    }
    let start = u32::from(registers[0]) << 16 | u32::from(registers[1]);
    let length = u32::from(registers[5]) * u32::from(registers[6]);
    if length == 0
        || length > 700_000
        || start < 0x0200_0000
        || start & 1 != 0
        || start.checked_add(length)? > 0x0220_0000
    {
        return None;
    }
    let mut header = [0; 26];
    header[..4].copy_from_slice(b"RTG1");
    for (index, value) in registers.iter().enumerate() {
        header[4 + index * 2..6 + index * 2].copy_from_slice(&value.to_be_bytes());
    }
    header[22..26].copy_from_slice(&length.to_be_bytes());
    Some(Layout {
        start,
        length,
        header,
    })
}

#[cfg(test)]
mod tests {
    use super::layout;

    #[test]
    fn exclusive_vram_end_and_size_limit() {
        let mut regs = [0x021f, 0xfffe, 0, 0, 0, 1, 2, 0x8322, 0];
        assert!(layout(regs).is_some());
        regs[6] = 3;
        assert!(layout(regs).is_none());
        regs[0] = 0xffff;
        assert!(layout(regs).is_none());
        regs[0] = 0x0200;
        regs[1] = 0;
        regs[5] = 1000;
        regs[6] = 700;
        assert!(layout(regs).is_some());
        regs[6] = 701;
        assert!(layout(regs).is_none());
    }

    #[test]
    fn bounded_framebuffer_header_matches_assembly() {
        let mut regs = [0u16; 9];
        regs[0] = 0x0200;
        regs[5] = 480;
        regs[6] = 720;
        regs[7] = 0x8322;
        let valid = layout(regs).unwrap();
        assert_eq!(valid.start, 0x0200_0000);
        assert_eq!(valid.length, 345_600);
        assert_eq!(&valid.header[..4], b"RTG1");
        assert_eq!(&valid.header[14..20], &[0x01, 0xe0, 0x02, 0xd0, 0x83, 0x22]);
        assert_eq!(&valid.header[22..], &345_600u32.to_be_bytes());
        regs[0] = 0x021f;
        assert!(layout(regs).is_none());
        regs[0] = 0x0200;
        regs[1] = 1;
        assert!(layout(regs).is_none());
        regs[1] = 0;
        regs[5] = 0;
        assert!(layout(regs).is_none());
        regs[5] = 480;
        regs[7] = 0;
        assert!(layout(regs).is_none());
    }
}
