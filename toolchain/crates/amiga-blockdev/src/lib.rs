//! Amiga block devices: geometry, block I/O, SCSI queries, and disk discovery.
//!
//! Pure helpers build everywhere and are host-tested; OS code is m68k only.
//! Derived from MIT-licensed code, Copyright (c) 2026 Stefan Skotte; see
//! LICENSE.upstream.
#![doc = include_str!("guide.md")]
#![no_std]
#![deny(missing_docs)]

#[cfg(target_arch = "m68k")]
mod device;
#[cfg(target_arch = "m68k")]
mod discover;
#[cfg(target_arch = "m68k")]
pub use device::{BlockDevice, Geometry};
#[cfg(target_arch = "m68k")]
pub use discover::{CANDIDATE_DRIVERS, MountedPartition, classify, discover, discover_driver, mounted_partition};

/// Storage reserved for NUL-terminated driver and display names.
pub const NAME_BYTES: usize = 40;
/// Maximum number of disks returned by discovery's fixed buffer.
pub const MAX_DISKS: usize = 32;

/// Media state observed during disk discovery.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DiskStatus {
    /// Device has not been probed or its state could not be determined.
    Unknown,
    /// Device opened, but no usable media was found.
    NoMedia,
    /// Media is present without a recognized RDB.
    Blank,
    /// Media has an RDB and is not known to be mounted.
    Rdb,
    /// A DOS device entry refers to this disk.
    Mounted,
}

/// A disk found by discovery. Names are NUL-terminated.
#[derive(Clone, Copy)]
pub struct DiskEntry {
    /// NUL-terminated exec device name.
    pub driver: [u8; NAME_BYTES],
    /// Unit number passed to `OpenDevice`.
    pub unit: u32,
    /// Capacity in whole mebibytes, rounded down.
    pub size_mb: u32,
    /// Discovery result for media and RDB state.
    pub status: DiskStatus,
    /// Whether this device has media and is suitable for partitions.
    pub partitionable: bool,
    /// NUL-terminated DOS volume name or device model when available.
    pub label: [u8; NAME_BYTES],
}

impl DiskEntry {
    /// Empty entry used to initialize a caller-provided discovery buffer.
    pub const EMPTY: Self = Self {
        driver: [0; NAME_BYTES],
        unit: 0,
        size_mb: 0,
        status: DiskStatus::Unknown,
        partitionable: false,
        label: [0; NAME_BYTES],
    };
}

/// Whether a device can be written without disturbing the running system.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Liveness {
    /// Known not to host a boot or mounted partition.
    Clear,
    /// At least one partition is mounted by DOS.
    Mounted,
    /// Contains the current boot volume.
    Boot,
    /// Boot identity is unknown, so writes cannot be assumed safe.
    Unknown,
}

/// Fails safe: if the boot device is unknown, a disk is never reported clear.
pub fn decide_liveness(is_boot: bool, is_mounted: bool, boot_known: bool) -> Liveness {
    if is_boot {
        Liveness::Boot
    } else if !boot_known {
        Liveness::Unknown
    } else if is_mounted {
        Liveness::Mounted
    } else {
        Liveness::Clear
    }
}

/// The bytes before the first NUL.
pub fn c_bytes(s: &[u8]) -> &[u8] {
    s.split(|&b| b == 0).next().unwrap_or(s)
}

/// Copies up to `out.len() - 1` bytes and NUL-terminates.
pub fn copy_c(out: &mut [u8], src: &[u8]) {
    if out.is_empty() {
        return;
    }
    let src = c_bytes(src);
    let n = src.len().min(out.len() - 1);
    out[..n].copy_from_slice(&src[..n]);
    out[n] = 0;
}

/// Index of `driver`/`unit` in `list`. Driver comparison is case-sensitive.
pub fn find(list: &[DiskEntry], driver: &[u8], unit: u32) -> Option<usize> {
    let driver = c_bytes(driver);
    list.iter().position(|d| d.unit == unit && c_bytes(&d.driver) == driver)
}

/// Adds a disk if new. Returns its index, or `None` when the list is full.
pub fn add_unique(list: &mut [DiskEntry], count: &mut usize, driver: &[u8], unit: u32) -> Option<usize> {
    if let Some(i) = find(&list[..*count], driver, unit) {
        return Some(i);
    }
    let slot = list.get_mut(*count)?;
    *slot = DiskEntry::EMPTY;
    slot.unit = unit;
    copy_c(&mut slot.driver, driver);
    *count += 1;
    Some(*count - 1)
}

/// Whole megabytes, rounded down, in 32-bit math.
pub fn blocks_to_mb(total_blocks: u32, block_bytes: u32) -> u32 {
    match 0x10_0000u32.checked_div(block_bytes) {
        None | Some(0) => 0,
        Some(per_mb) => total_blocks / per_mb,
    }
}

/// A printable name of at most 60 bytes ending in ".device" with a non-empty stem.
pub fn is_device_name(s: &[u8]) -> bool {
    let s = c_bytes(s);
    s.len() >= 8
        && s.len() <= 60
        && s.iter().all(|b| (0x20..=0x7E).contains(b))
        && s[s.len() - 7..].eq_ignore_ascii_case(b".device")
}

/// Has media and is not a floppy (exactly `trackdisk.device`).
pub fn is_partitionable(driver: &[u8], total_blocks: u32) -> bool {
    total_blocks != 0 && c_bytes(driver) != b"trackdisk.device"
}

/// Decodes READ CAPACITY(10) as `(block_bytes, total_blocks)`. `None` means the
/// disk is too large for this command.
pub fn parse_read_capacity10(r: &[u8; 8]) -> Option<(u32, u32)> {
    let last = u32::from_be_bytes([r[0], r[1], r[2], r[3]]);
    let size = u32::from_be_bytes([r[4], r[5], r[6], r[7]]);
    if last == u32::MAX {
        return None;
    }
    Some((if size == 0 { 512 } else { size }, last + 1))
}

/// A consistent `(cylinders, heads, sectors)` for a disk that reports only a size.
pub fn synth_chs(total_blocks: u32) -> (u32, u32, u32) {
    if total_blocks == 0 {
        (0, 0, 0)
    } else if total_blocks < 16 * 63 {
        (total_blocks, 1, 1)
    } else {
        (total_blocks / (16 * 63), 16, 63)
    }
}
