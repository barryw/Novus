//! ScreenMode editor preferences in a big-endian IFF FORM PREF.

/// The meaningful fields of the NDK ScreenModePrefs record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScreenModePreference {
    /// Display database mode ID.
    pub display_id: u32,
    /// Requested screen width (zero or 0xffff selects the default).
    pub width: u16,
    /// Requested screen height (zero or 0xffff selects the default).
    pub height: u16,
    /// Requested bitmap depth.
    pub depth: u16,
    /// ScreenMode control flags, including auto-scroll.
    pub control: u16,
}

impl ScreenModePreference {
    /// Encode a new preference with zeroed reserved fields and a version-zero PRHD.
    pub fn to_iff(self) -> [u8; 62] {
        let mut data = [0; 62];
        data[..4].copy_from_slice(b"FORM");
        data[4..8].copy_from_slice(&54u32.to_be_bytes());
        data[8..16].copy_from_slice(b"PREFPRHD");
        data[16..20].copy_from_slice(&6u32.to_be_bytes());
        data[26..30].copy_from_slice(b"SCRM");
        data[30..34].copy_from_slice(&28u32.to_be_bytes());
        data[50..54].copy_from_slice(&self.display_id.to_be_bytes());
        data[54..56].copy_from_slice(&self.width.to_be_bytes());
        data[56..58].copy_from_slice(&self.height.to_be_bytes());
        data[58..60].copy_from_slice(&self.depth.to_be_bytes());
        data[60..62].copy_from_slice(&self.control.to_be_bytes());
        data
    }

    /// Read one SCRM record. Skip unknown chunks and their IFF padding.
    pub fn from_iff(data: &[u8]) -> Option<Self> {
        let form_size = u32::from_be_bytes(data.get(4..8)?.try_into().ok()?) as usize;
        if data.get(..4)? != b"FORM" || data.get(8..12)? != b"PREF" || form_size != data.len() - 8 {
            return None;
        }
        let mut chunks = &data[12..];
        let mut mode = None;
        while !chunks.is_empty() {
            let tag = chunks.get(..4)?;
            let size = u32::from_be_bytes(chunks.get(4..8)?.try_into().ok()?) as usize;
            let payload = &chunks[8..];
            let body = payload.get(..size)?;
            chunks = payload.get(size.checked_add(size & 1)?..)?;
            if tag == b"SCRM" {
                if mode.is_some() { return None; }
                mode = Some(Self {
                    display_id: u32::from_be_bytes(body.get(16..20)?.try_into().ok()?),
                    width: u16::from_be_bytes(body.get(20..22)?.try_into().ok()?),
                    height: u16::from_be_bytes(body.get(22..24)?.try_into().ok()?),
                    depth: u16::from_be_bytes(body.get(24..26)?.try_into().ok()?),
                    control: u16::from_be_bytes(body.get(26..28)?.try_into().ok()?),
                });
            }
        }
        mode
    }

    /// Compare a concrete Workbench screen with the requested geometry and mode.
    pub fn matches(&self, id: u32, width: u16, height: u16, depth: u16) -> bool {
        // The default monitor may be resolved by graphics.library to a concrete monitor ID.
        const MONITOR_ID_MASK: u32 = 0xffff1000;
        let id_matches = self.display_id == id || (self.display_id & MONITOR_ID_MASK == 0
            && self.display_id == id & 0xffff);
        id_matches && self.depth == depth
            && (matches!(self.width, 0 | u16::MAX) || self.width == width)
            && (matches!(self.height, 0 | u16::MAX) || self.height == height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_unknown_odd_chunk_and_bounds() {
        let mode = ScreenModePreference { display_id: 0x50001102, width: 720, height: 480, depth: 16, control: 2 };
        let mut data = mode.to_iff().to_vec();
        assert_eq!(&data[50..], &[0x50,0,0x11,2,2,0xd0,1,0xe0,0,16,0,2]);
        data.splice(12..12, *b"JUNK\0\0\0\x01x\0");
        data[4..8].copy_from_slice(&64u32.to_be_bytes());
        assert_eq!(ScreenModePreference::from_iff(&data), Some(mode));
        data[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(ScreenModePreference::from_iff(&data), None);
        let mut duplicate = mode.to_iff().to_vec();
        duplicate.extend_from_slice(&mode.to_iff()[26..]);
        duplicate[4..8].copy_from_slice(&90u32.to_be_bytes());
        assert_eq!(ScreenModePreference::from_iff(&duplicate), None);
    }

    #[test]
    fn explicit_and_default_modes_keep_depth_and_geometry_checks() {
        let mode = ScreenModePreference { display_id: 0x9004, width: 0, height: 0xffff, depth: 8, control: 0 };
        let default = ScreenModePreference { display_id: 0x8004, ..mode };
        assert!(default.matches(0x28004, 640, 512, 8));
        assert!(!default.matches(0x29004, 640, 512, 8));
        assert!(!mode.matches(0x50001000, 720, 480, 8));
        assert!(!default.matches(0x28004, 640, 512, 16));
    }
}
