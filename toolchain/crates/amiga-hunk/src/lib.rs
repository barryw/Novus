//! Small, allocation-free helpers for inspecting Amiga hunk load files.
//! Derived from HDPart's MIT-licensed fsload.c; see LICENSE.upstream.
#![doc = include_str!("guide.md")]
#![no_std]
#![deny(missing_docs)]

/// DOS type used by PFS3 filesystem images.
pub const PFS3: u32 = 0x5046_5303;
/// DOS type used by SFS2 filesystem images.
pub const SFS2: u32 = 0x5346_5302;
/// DOS type used by PDS3 filesystem images.
pub const PDS3: u32 = 0x5044_5303;

/// Checks for the four-byte `HUNK_HEADER` magic at the start of a load file.
pub fn has_hunk_header(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0, 0, 3, 0xf3])
}

fn number_pair(bytes: &[u8], start: usize, end: usize) -> Option<(u32, usize)> {
    let mut pos = start;
    let mut major = 0u32;
    if pos >= end || !bytes[pos].is_ascii_digit() {
        return None;
    }
    while pos < end && bytes[pos].is_ascii_digit() {
        major = major
            .saturating_mul(10)
            .saturating_add((bytes[pos] - b'0') as u32)
            .min(65535);
        pos += 1;
    }
    if pos >= end || bytes[pos] != b'.' {
        return None;
    }
    pos += 1;
    if pos >= end || !bytes[pos].is_ascii_digit() {
        return None;
    }
    let mut minor = 0u32;
    while pos < end && bytes[pos].is_ascii_digit() {
        minor = minor
            .saturating_mul(10)
            .saturating_add((bytes[pos] - b'0') as u32)
            .min(65535);
        pos += 1;
    }
    Some(((major << 16) | minor, pos))
}

/// Finds a filesystem version and returns `(major << 16) | minor`.
///
/// Searches a `$VER:` string first, then a `name major.minor (` pattern.
/// Components above 65535 are clamped; returns zero when no version is found.
pub fn version(bytes: &[u8]) -> u32 {
    if let Some(cookie) = bytes.windows(5).position(|w| w == b"$VER:") {
        let start = cookie + 5;
        let end = bytes.len().min(start.saturating_add(200));
        let mut pos = start;
        while pos < end {
            if let Some((v, _)) = number_pair(bytes, pos, end) {
                return v;
            }
            if bytes[pos].is_ascii_digit() {
                while pos < end && bytes[pos].is_ascii_digit() {
                    pos += 1;
                }
            } else {
                pos += 1;
            }
        }
    }
    for (pos, &byte) in bytes.iter().enumerate() {
        if byte == b' ' {
            if let Some((v, end)) = number_pair(bytes, pos + 1, bytes.len()) {
                if bytes.get(end..end + 2) == Some(b" (") {
                    return v;
                }
            }
        }
    }
    0
}

/// Guesses a filesystem DOS type from repeated `PFS`, `SFS`, or `PDS` markers.
///
/// At least two matching markers with a fourth byte no larger than 15 are
/// required. This is a heuristic for hunk images without explicit DOS type
/// metadata; `None` means no family met that threshold.
pub fn dos_type(bytes: &[u8]) -> Option<u32> {
    let (mut pfs, mut sfs, mut pds) = (0u32, 0u32, 0u32);
    for w in bytes.windows(4) {
        if w[3] > 15 {
            continue;
        }
        match &w[..3] {
            b"PFS" => pfs += 1,
            b"SFS" => sfs += 1,
            b"PDS" => pds += 1,
            _ => {}
        }
    }
    if sfs >= 2 && sfs >= pfs && sfs >= pds {
        Some(SFS2)
    } else if pfs >= 2 && pfs >= pds {
        Some(PFS3)
    } else if pds >= 2 {
        Some(PDS3)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hunk_header_and_metadata() {
        assert!(has_hunk_header(&[0, 0, 3, 0xf3]));
        assert!(!has_hunk_header(&[0, 0, 3]));
        assert_eq!(version(b"\0$VER: pfs3aio 19.2 (x)"), (19 << 16) | 2);
        assert_eq!(
            version(b"SmartFilesystem 1.279 (23.12.2007)"),
            (1 << 16) | 279
        );
        assert_eq!(version(b"ratio 4.3 aspect"), 0);
        assert_eq!(version(b"$VER: Name 999999999999.3"), (65535 << 16) | 3);
        assert_eq!(dos_type(b"SFS\x02____SFS\x00____PFS\x03"), Some(SFS2));
        assert_eq!(dos_type(b"PFS\x01____PFS\x02____PDS\x03"), Some(PFS3));
        assert_eq!(dos_type(b"PDS\x03____PDS\x02"), Some(PDS3));
        assert_eq!(dos_type(b"SFS\x02"), None);
    }
}
