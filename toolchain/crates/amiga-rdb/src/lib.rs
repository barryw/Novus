//! Amiga Rigid Disk Block model: parse, validate, edit, checksum, and save.
//!
//! Pure logic over the [`Disk`] trait, with no OS calls, so it is host-testable.
//! Derived from MIT-licensed code, Copyright (c) 2026 Stefan Skotte; see
//! LICENSE.upstream.
//!
//! A freshly initialized model serializes byte-for-byte like the original C.
//! Deliberate differences:
//! 1. BadBlockList and DriveInit are retained. Save verifies each retained chain
//!    and returns `ERR_CHAIN`, writing nothing, if it is unreadable as its type,
//!    cyclic, or inside the blocks Save is about to overwrite.
//! 2. SummedLongs > 128 fails the checksum (C reads past the 512-byte buffer).
//! 3. `largest_free_gap` terminates when cylinder + 1 wraps (C spins forever).
//! 4. Save starts from each parsed RDSK/PART/FSHD block and changes only modeled
//!    fields, so vendor strings, DevFlags, and the rest survive.
//! 5. An RDSK found above block 0 stays there; metadata follows it.
//! 6. Parse flags chains it could not read fully; Save then returns
//!    `ERR_INCOMPLETE` instead of destroying what parse skipped.
#![doc = include_str!("guide.md")]
#![no_std]
#![deny(missing_docs)]

extern crate alloc;

use alloc::boxed::Box;
use core::fmt;
use core::ptr;

/// Size of each RDB metadata block in bytes.
pub const BLOCK_BYTES: u32 = 512;
/// Maximum partition entries held by a [`Model`].
pub const MAX_PARTS: usize = 32;
/// Maximum filesystem headers held by a [`Model`].
pub const MAX_FS: usize = 8;
/// Bytes reserved for each NUL-terminated partition or filesystem name.
pub const NAME_LEN: usize = 32;
/// RDB linked-list terminator.
pub const NULL_BLOCK: u32 = 0xFFFF_FFFF;
/// `pb_Flags` bit that marks a bootable partition.
pub const PBFF_BOOTABLE: u32 = 1;
/// `pb_Flags` bit that prevents automatic mounting.
pub const PBFF_NOMOUNT: u32 = 2;
/// Default cylinders reserved for RDB metadata.
pub const RESERVED_CYLS: u32 = 2;
/// Minimum number of blocks reserved for RDB metadata.
pub const RESERVED_MIN_BLOCKS: u32 = 1024;
/// `DOS\3` international Fast File System DosType.
pub const DOSTYPE_FFS_INTL: u32 = 0x444F_5303;
/// Default `DosEnvec.de_MaxTransfer` value.
pub const DEFAULT_MAXTRANSFER: u32 = 0x7FFF_FFFF;
/// Default `DosEnvec.de_Mask` value.
pub const DEFAULT_MASK: u32 = 0x7FFF_FFFE;
/// Filesystem segment loaded from this disk's RDB.
pub const FS_EMBEDDED: u8 = 0;
/// Filesystem header whose segment came from an external file.
pub const FS_FILE: u8 = 1;
/// Filesystem header copied from another RDB.
pub const FS_COPIED: u8 = 2;
/// Maximum size accepted for one embedded filesystem image.
pub const MAX_FS_IMAGE_BYTES: usize = 512 * 1024;
/// Default filesystem header patch flags for a new image.
pub const FS_PATCH_DEFAULT: u32 = 0x1B0;

/// Parses common filesystem names or an eight-digit hexadecimal DosType.
pub fn parse_dos_type(text: &str) -> Option<u32> {
    let bytes = text.as_bytes();
    if bytes.len() == 4 && bytes[..3].eq_ignore_ascii_case(b"DOS") && (b'0'..=b'7').contains(&bytes[3]) {
        return Some(0x444F_5300 | (bytes[3] - b'0') as u32);
    }
    if text.eq_ignore_ascii_case("FFS") { return Some(DOSTYPE_FFS_INTL) }
    if text.eq_ignore_ascii_case("PFS3") { return Some(0x5046_5303) }
    if text.eq_ignore_ascii_case("SFS2") { return Some(0x5346_5302) }
    if text.eq_ignore_ascii_case("PDS3") { return Some(0x5044_5303) }
    let digits = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")).unwrap_or(text);
    (digits.len() == 8 && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(digits, 16).ok()).flatten()
}

/// Operation completed successfully.
pub const OK: i32 = 0;
/// Requested partition does not fit a free cylinder range.
pub const ERR_NO_SPACE: i32 = -1;
/// Partition name already exists.
pub const ERR_DUP_NAME: i32 = -2;
/// Partition or filesystem table reached its fixed capacity.
pub const ERR_TOO_MANY: i32 = -3;
/// Name is empty, invalid, or too long for the RDB field.
pub const ERR_BAD_NAME: i32 = -4;
/// Partition cylinder ranges overlap.
pub const ERR_OVERLAP: i32 = -5;
/// Block or segment allocation I/O failed.
pub const ERR_IO: i32 = -6;
/// No valid RDSK block was found.
pub const ERR_NO_RDB: i32 = -7;
/// Numeric argument or cylinder range is invalid.
pub const ERR_RANGE: i32 = -8;
/// Reserved RDB area cannot fit serialized metadata.
pub const ERR_NO_RDB_SPACE: i32 = -9;
/// Port-only: a retained BadBlockList/DriveInit chain blocks the save.
pub const ERR_CHAIN: i32 = -10;
/// Port-only: parse skipped part of a chain, so saving would lose it.
pub const ERR_INCOMPLETE: i32 = -11;
/// Filesystem image is not a valid hunk load file or exceeds limits.
pub const ERR_BAD_IMAGE: i32 = -12;
/// Filesystem DosType already exists in the model.
pub const ERR_DUP_FS: i32 = -13;

/// RDB operation failure, carrying one of this crate's `ERR_*` codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RdbError(
    /// Numeric RDB error code.
    pub i32,
);

impl fmt::Display for RdbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self.0 {
            ERR_NO_SPACE => "no space for partition",
            ERR_DUP_NAME => "duplicate partition name",
            ERR_TOO_MANY => "table full",
            ERR_BAD_NAME => "invalid partition name",
            ERR_OVERLAP => "partitions overlap",
            ERR_IO => "disk I/O or allocation failed",
            ERR_NO_RDB => "RDB not found",
            ERR_RANGE => "value out of range",
            ERR_NO_RDB_SPACE => "no space in RDB reserved area",
            ERR_CHAIN => "retained RDB chain is invalid",
            ERR_INCOMPLETE => "RDB chain was not fully read",
            ERR_BAD_IMAGE => "invalid filesystem image",
            ERR_DUP_FS => "duplicate filesystem DosType",
            _ => "unknown RDB error",
        };
        f.write_str(message)
    }
}

/// Owns an RDB model and its segment allocations alongside the backing disk.
///
/// Segment memory is released through [`Disk::seg_free`] when the session drops.
pub struct RdbSession<D: Disk> {
    model: Box<Model>,
    disk: D,
}

impl<D: Disk> RdbSession<D> {
    /// Reads the existing RDB, returning a code if parsing fails.
    ///
    /// Any partially allocated filesystem segments are released on failure.
    pub fn read(mut disk: D) -> Result<Self, RdbError> {
        let mut model = Box::new(Model::zeroed());
        let rc = model.parse(&mut disk);
        if rc != OK {
            model.free_segments(&mut disk);
            return Err(RdbError(rc));
        }
        Ok(Self { model, disk })
    }

    /// Starts a new RDB model for the supplied disk geometry.
    ///
    /// The disk is unchanged until [`Self::save`] is called.
    pub fn initialize(disk: D, cylinders: u32, heads: u32, sectors: u32) -> Self {
        let mut model = Box::new(Model::zeroed());
        model.init(cylinders, heads, sectors);
        Self { model, disk }
    }

    /// Borrows the parsed or initialized model.
    pub fn model(&self) -> &Model { &self.model }
    /// Borrows the model for validated edits before saving.
    pub fn model_mut(&mut self) -> &mut Model { &mut self.model }

    /// Validates and writes the model to the backing disk.
    ///
    /// Refuses invalid layouts and unsafe retained chains before the first
    /// write. A later disk I/O error can leave a partial metadata update.
    pub fn save(&mut self) -> Result<(), RdbError> {
        match self.model.serialize(&mut self.disk) {
            OK => Ok(()),
            rc => Err(RdbError(rc)),
        }
    }

    /// Copies a hunk filesystem image into RDB segment storage.
    ///
    /// Returns the index of its new filesystem header.
    pub fn add_filesystem_image(&mut self, image: &[u8], name: &[u8], dos_type: u32, version: u32) -> Result<usize, RdbError> {
        let result = self.model.add_filesystem_image(&mut self.disk, image, name, dos_type, version);
        if result < 0 { Err(RdbError(result)) } else { Ok(result as usize) }
    }

    /// Copies a filesystem header and its image from another model.
    ///
    /// Returns the new header index.
    pub fn copy_filesystem(&mut self, source: &FileSys) -> Result<usize, RdbError> {
        let result = self.model.copy_filesystem(&mut self.disk, source);
        if result < 0 { Err(RdbError(result)) } else { Ok(result as usize) }
    }

    /// Removes one filesystem header and frees its segment memory.
    pub fn remove_filesystem(&mut self, index: usize) -> Result<(), RdbError> {
        match self.model.remove_filesystem(&mut self.disk, index) {
            OK => Ok(()),
            rc => Err(RdbError(rc)),
        }
    }
}

impl<D: Disk> Drop for RdbSession<D> {
    fn drop(&mut self) {
        self.model.free_segments(&mut self.disk);
    }
}

/// A disk block, longword-aligned so RDB fields load with one `move.l`.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(C, align(4))]
pub struct Block(
    /// Raw 512-byte on-disk block.
    pub [u8; 512],
);

impl Block {
    /// All-zero block, useful for initializing a metadata buffer.
    pub const ZERO: Block = Block([0; 512]);
}
impl core::ops::Deref for Block {
    type Target = [u8; 512];
    #[inline(always)]
    fn deref(&self) -> &[u8; 512] {
        &self.0
    }
}
impl core::ops::DerefMut for Block {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut [u8; 512] {
        &mut self.0
    }
}

const ID_RDSK: u32 = 0x5244_534B;
const ID_PART: u32 = 0x5041_5254;
const ID_FSHD: u32 = 0x4653_4844;
const ID_LSEG: u32 = 0x4C53_4547;
const ID_BADB: u32 = 0x4241_4442;
const LSEG_PAYLOAD: u32 = 492;
const LOCATION_LIMIT: u32 = 16;
const SUMMED: u32 = 64;
const ENV: usize = 128;
const CHAIN_GUARD: u32 = 4096;

/// Block device plus segment heap. Read/write return `true` on failure,
/// matching C's `BlockIO`. `seg_free` must accept null.
pub trait Disk {
    /// Reads `block` into `buf`; returns `true` on failure.
    fn read(&mut self, block: u32, buf: &mut Block) -> bool;
    /// Writes `buf` to `block`; returns `true` on failure.
    fn write(&mut self, block: u32, buf: &Block) -> bool;
    /// Allocates `n` bytes for a filesystem segment or returns null.
    fn seg_alloc(&mut self, n: u32) -> *mut u8;
    /// # Safety
    /// `p` is null or came from this disk's `seg_alloc` and is not used again.
    unsafe fn seg_free(&mut self, p: *mut u8);
}

// repr(C), scalars first: LLVM's m68k backend spends a scratch register and six
// extra bytes on every field access at a displacement of 128 or more.
#[derive(Clone, Copy)]
#[repr(C)]
/// One partition's DOS environment, name, flags, and original on-disk block.
///
/// Cylinder bounds are inclusive. `raw` preserves unmodeled vendor fields
/// when [`Model::serialize`] writes an edited partition.
pub struct Partition {
    // First seven longs follow ENV_IDX.
    /// First cylinder occupied by the partition.
    pub low_cyl: u32,
    /// Last cylinder occupied by the partition, inclusive.
    pub high_cyl: u32,
    /// DOS filesystem buffer count (`de_NumBuffers`).
    pub num_buffers: u32,
    /// Largest transfer allowed by the device (`de_MaxTransfer`).
    pub maxtransfer: u32,
    /// DMA address mask (`de_Mask`).
    pub mask: u32,
    /// Boot priority (`de_BootPri`).
    pub boot_pri: i32,
    /// Four-byte filesystem DosType.
    pub dos_type: u32,
    /// Raw PART flags, including [`PBFF_NOMOUNT`].
    pub flags: u32,
    /// Whether [`PBFF_BOOTABLE`] is set in the PART flags.
    pub bootable: bool,
    /// NUL-terminated partition name.
    pub name: [u8; NAME_LEN],
    /// The block this came from; Save edits a copy of it.
    pub has_raw: bool,
    /// Original PART block, used to retain fields this model does not edit.
    pub raw: Block,
}

/// The first ten longs are FSHD offsets 32..72, in order.
#[repr(C)]
pub struct FileSys {
    /// Filesystem DosType matched against partitions.
    pub dos_type: u32,
    /// Packed `(major << 16) | minor` version.
    pub version: u32,
    /// FileSysHeader patch flags applied when DOS creates a device node.
    pub patch_flags: u32,
    /// Device-node type field from the FSHD.
    pub dn_type: u32,
    /// Device-node task field from the FSHD.
    pub dn_task: u32,
    /// Device-node lock field from the FSHD.
    pub dn_lock: u32,
    /// Device-node handler field from the FSHD.
    pub dn_handler: u32,
    /// Device-node stack size from the FSHD.
    pub dn_stack: u32,
    /// Device-node priority from the FSHD.
    pub dn_pri: u32,
    /// Device-node startup field from the FSHD.
    pub dn_startup: u32,
    /// Device-node global vector from the FSHD.
    pub dn_globalvec: u32,
    seg_len: u32,
    seg_data: *mut u8,
    /// NUL-terminated display name for this filesystem entry.
    pub name: [u8; NAME_LEN],
    /// Image provenance: [`FS_EMBEDDED`], [`FS_FILE`], or [`FS_COPIED`].
    pub source: u8,
    has_raw: bool,
    raw: Block,
}

impl FileSys {
    /// Creates an empty header with no segment and zeroed metadata.
    pub const fn zeroed() -> Self {
        // SAFETY: integers, false, and null pointers are all valid zero bytes.
        unsafe { core::mem::MaybeUninit::zeroed().assume_init() }
    }

    /// Sets the hunk image stored in this filesystem header.
    ///
    /// # Safety
    /// `p` must be valid for `len` bytes for as long as this model uses it.
    /// The model does not own a segment supplied through this method unless it
    /// was allocated by the same [`Disk`] that will later free it.
    pub unsafe fn set_seg(&mut self, p: *mut u8, len: u32) {
        self.seg_data = p;
        self.seg_len = len;
    }
    /// Borrows the image bytes, or an empty slice when no segment is set.
    pub fn seg(&self) -> &[u8] {
        if self.seg_data.is_null() {
            return &[];
        }
        // SAFETY: set_seg's contract, or a buffer filled by parse.
        unsafe { core::slice::from_raw_parts(self.seg_data, self.seg_len as usize) }
    }
    /// Returns the segment pointer for interoperability with RDB loaders.
    pub fn seg_ptr(&self) -> *mut u8 {
        self.seg_data
    }
}

#[repr(C)]
/// Editable RDB geometry, partitions, filesystems, and preserved disk fields.
///
/// Use [`RdbSession`] when a disk-backed model also owns filesystem segments.
pub struct Model {
    // On-disk order at RDSK offset 64.
    /// Total cylinder count reported in RDSK.
    pub cylinders: u32,
    /// Sectors per track.
    pub sectors: u32,
    /// Heads per cylinder.
    pub heads: u32,
    /// Logical block size in bytes.
    pub block_bytes: u32,
    // On-disk order at RDSK offset 128.
    /// First block reserved for RDB metadata.
    pub rdb_blocks_lo: u32,
    /// Last block reserved for RDB metadata.
    pub rdb_blocks_hi: u32,
    /// First cylinder available to partitions.
    pub lo_cyl: u32,
    /// Last cylinder available to partitions, inclusive.
    pub hi_cyl: u32,
    /// Logical blocks per cylinder.
    pub cyl_blocks: u32,
    /// Retained verbatim; set to `NULL_BLOCK` to deliberately drop the chain.
    pub bad_block_list: u32,
    /// Retained verbatim; set to `NULL_BLOCK` to deliberately drop the chain.
    pub drive_init: u32,
    /// Number of initialized entries in [`Self::parts`].
    pub num_parts: usize,
    /// Number of initialized entries in [`Self::fs`].
    pub num_fs: usize,
    /// Block the RDSK was found in; Save writes it back there.
    pub rdsk_block: u32,
    /// Parse could not read a whole chain; Save refuses until this is cleared.
    pub incomplete: bool,
    has_raw: bool,
    rdsk_raw: Block,
    /// Fixed-capacity partition storage; only first `num_parts` are active.
    pub parts: [Partition; MAX_PARTS],
    /// Fixed-capacity filesystem storage; only first `num_fs` are active.
    pub fs: [FileSys; MAX_FS],
}

#[inline(always)]
fn be(b: &Block, o: usize) -> u32 {
    debug_assert!(o <= 508 && o % 4 == 0);
    // SAFETY: callers pass a longword offset inside the 4-aligned block.
    unsafe { u32::from_be(b.0.as_ptr().add(o).cast::<u32>().read()) }
}

#[inline(always)]
fn put(b: &mut Block, o: usize, v: u32) {
    debug_assert!(o <= 508 && o % 4 == 0);
    // SAFETY: as in `be`.
    unsafe { b.0.as_mut_ptr().add(o).cast::<u32>().write(v.to_be()) }
}

/// DosEnvec index of each of `Partition`'s first seven longs, and its default
/// when de_TableSize says the field is absent.
const ENV_IDX: [u8; 7] = [9, 10, 11, 13, 14, 15, 16];
const ENV_DEF: [u32; 7] = [0, 0, 0, DEFAULT_MAXTRANSFER, DEFAULT_MASK, 0, DOSTYPE_FFS_INTL];
const RUN_128: usize = core::mem::offset_of!(Model, rdb_blocks_lo);

/// # Safety
/// `dst` is valid for `n` longs and `off + n * 4 <= 512`.
#[inline(never)]
unsafe fn get_longs(b: &Block, off: usize, dst: *mut u32, n: usize) {
    let mut i = 0;
    while i < n {
        unsafe { dst.add(i).write(be(b, off + i * 4)) };
        i += 1;
    }
}

/// # Safety
/// `src` is valid for `n` longs and `off + n * 4 <= 512`.
#[inline(never)]
unsafe fn put_longs(b: &mut Block, off: usize, src: *const u32, n: usize) {
    let mut i = 0;
    while i < n {
        put(b, off + i * 4, unsafe { src.add(i).read() });
        i += 1;
    }
}

fn sum_longs(b: &Block, n: u32) -> u32 {
    let (mut sum, mut i) = (0u32, 0usize);
    while i < n as usize {
        sum = sum.wrapping_add(be(b, i * 4));
        i += 1;
    }
    sum
}

/// `summed` above 128 is clamped, and `chk_off` forced to a longword in the block.
#[inline(never)]
pub fn set_checksum(b: &mut Block, summed: u32, chk_off: usize) {
    let chk_off = chk_off.min(508) & !3;
    put(b, chk_off, 0);
    let sum = sum_longs(b, summed.min(128));
    put(b, chk_off, sum.wrapping_neg());
}

#[inline(never)]
/// Checks whether the first `summed` big-endian longwords sum to zero.
///
/// Returns `false` when the declared checksum extends beyond one block.
pub fn checksum_ok(b: &Block, summed: u32) -> bool {
    summed <= 128 && sum_longs(b, summed) == 0
}

#[inline(never)]
/// Rounds a size in mebibytes up to whole cylinders, with a minimum of one.
///
/// A zero block size selects [`BLOCK_BYTES`]. Arithmetic follows the RDB's
/// 32-bit geometry fields and can wrap for very large inputs.
pub fn mb_to_cyls(mb: u32, cyl_blocks: u32, block_bytes: u32) -> u32 {
    let bb = if block_bytes == 0 { BLOCK_BYTES } else { block_bytes };
    if cyl_blocks == 0 {
        return 1;
    }
    let total = mb.wrapping_mul(0x10_0000 / bb);
    (total.wrapping_add(cyl_blocks).wrapping_sub(1) / cyl_blocks).max(1)
}

#[inline(never)]
/// Converts cylinders to whole mebibytes, rounded down.
///
/// A zero block size selects [`BLOCK_BYTES`]. Returns zero if the block size
/// exceeds one mebibyte.
pub fn cyls_to_mb(cyls: u32, cyl_blocks: u32, block_bytes: u32) -> u32 {
    let bb = if block_bytes == 0 { BLOCK_BYTES } else { block_bytes };
    match 0x10_0000 / bb {
        0 => 0,
        per_mb => cyls.wrapping_mul(cyl_blocks) / per_mb,
    }
}

#[inline(never)]
/// Number of 492-byte LSEG payload blocks needed to store `seg_len` bytes.
pub fn lseg_block_count(seg_len: u32) -> u32 {
    seg_len.wrapping_add(LSEG_PAYLOAD - 1) / LSEG_PAYLOAD
}

/// C-string equality over slices: the end of a slice acts as NUL.
fn name_eq(a: &[u8], b: &[u8]) -> bool {
    let mut i = 0;
    loop {
        let x = if i < a.len() { a[i] } else { 0 };
        let y = if i < b.len() { b[i] } else { 0 };
        if x != y {
            return false;
        }
        if x == 0 {
            return true;
        }
        i += 1;
    }
}

fn copy_name(dst: &mut [u8; NAME_LEN], src: &[u8]) {
    let mut i = 0;
    while i < NAME_LEN - 1 && i < src.len() && src[i] != 0 {
        dst[i] = src[i];
        i += 1;
    }
    dst[i] = 0;
}

/// Does the BSTR at PART offset 36 already decode to `name`?
fn bstr_matches(b: &Block, name: &[u8; NAME_LEN]) -> bool {
    let len = (b[36] as usize).min(NAME_LEN - 1);
    name[len] == 0 && b[37..37 + len] == name[..len]
}

fn write_bstr(b: &mut Block, name: &[u8; NAME_LEN]) {
    b[36..68].fill(0);
    let mut n = 0;
    while n < NAME_LEN - 1 && name[n] != 0 {
        b[37 + n] = name[n];
        n += 1;
    }
    b[36] = n as u8;
}

fn bad_name(name: &[u8]) -> bool {
    name.first().copied().unwrap_or(0) == 0
}

fn dostype_name(out: &mut [u8; NAME_LEN], t: u32) {
    let [c0, c1, c2, v] = t.to_be_bytes();
    if (32..127).contains(&c0) && (32..127).contains(&c1) && (32..127).contains(&c2) {
        out[0] = c0;
        out[1] = c1;
        out[2] = c2;
        out[3] = b'\\';
        out[4] = b'0' + if v <= 9 { v } else { 0 };
        out[5] = 0;
    } else {
        out[0] = b'0';
        out[1] = b'x';
        let mut i = 0;
        while i < 8 {
            let n = (t >> ((7 - i) * 4)) as u8 & 15;
            out[2 + i] = if n < 10 { b'0' + n } else { b'A' + n - 10 };
            i += 1;
        }
        out[10] = 0;
    }
}

/// Returns the block holding a valid RDSK (left in `b`), -1 for none, -2 on I/O error.
fn find_rdsk(d: &mut dyn Disk, b: &mut Block) -> i32 {
    let mut n = 0;
    while n < LOCATION_LIMIT {
        if d.read(n, b) {
            return -2;
        }
        if be(b, 0) == ID_RDSK && checksum_ok(b, be(b, 4)) {
            return n as i32;
        }
        n += 1;
    }
    -1
}

#[inline(never)]
/// Probes the first 16 blocks for a checksum-valid RDSK.
///
/// Returns [`OK`], [`ERR_NO_RDB`], or [`ERR_IO`]; no disk writes occur.
pub fn present(d: &mut dyn Disk) -> i32 {
    let mut b = Block::ZERO;
    match find_rdsk(d, &mut b) {
        -1 => ERR_NO_RDB,
        -2 => ERR_IO,
        _ => OK,
    }
}

/// Walk one retained chain, read-only. Fails closed.
fn check_chain(d: &mut dyn Disk, first: u32, id: u32, rdsk: u32, high: u32, b: &mut Block) -> i32 {
    let (mut n, mut guard) = (first, 0);
    while n != NULL_BLOCK && n != 0 {
        guard += 1;
        if guard >= CHAIN_GUARD || (n >= rdsk && n <= high) {
            return ERR_CHAIN;
        }
        if d.read(n, b) {
            return ERR_IO;
        }
        if be(b, 0) != id || !checksum_ok(b, be(b, 4)) {
            return ERR_CHAIN;
        }
        n = be(b, 16);
    }
    OK
}

/// Fill the header common to all block types we write.
#[inline(never)]
fn start_block(b: &mut Block, id: u32, summed: u32, next: u32) {
    b.fill(0);
    put(b, 0, id);
    put(b, 4, summed);
    put(b, 12, 7);
    put(b, 16, next);
}

impl Model {
    /// All-zero is a valid (empty) model; usable for a `static`.
    pub const fn zeroed() -> Self {
        // SAFETY: integers, false, and null pointers are all valid zero bytes.
        unsafe { core::mem::MaybeUninit::zeroed().assume_init() }
    }

    fn clear(&mut self) {
        // SAFETY: as in `zeroed`.
        unsafe { ptr::write_bytes(self as *mut Self, 0, 1) }
        self.bad_block_list = NULL_BLOCK;
        self.drive_init = NULL_BLOCK;
    }

    #[inline(never)]
    /// Replaces this model with an empty RDB using the supplied geometry.
    ///
    /// Reserves at least two cylinders for metadata; call [`Self::serialize`]
    /// to write the result.
    pub fn init(&mut self, cyl: u32, heads: u32, sectors: u32) {
        self.clear();
        self.cylinders = cyl;
        self.heads = heads;
        self.sectors = sectors;
        self.block_bytes = BLOCK_BYTES;
        let cb = heads.wrapping_mul(sectors);
        self.cyl_blocks = cb;
        self.hi_cyl = cyl.saturating_sub(1);
        let mut rc = RESERVED_CYLS;
        if cb != 0 {
            rc = rc.max(RESERVED_MIN_BLOCKS.wrapping_add(cb).wrapping_sub(1) / cb);
            if cyl > 8 {
                rc = rc.min(cyl / 4);
            }
            rc = rc.max(RESERVED_CYLS);
        }
        self.lo_cyl = rc;
        self.rdb_blocks_hi = rc.wrapping_mul(cb).wrapping_sub(1);
    }

    /// Live partitions. The clamp also removes every bounds-check panic path.
    #[inline]
    pub fn parts(&self) -> &[Partition] {
        let n = self.num_parts.min(MAX_PARTS);
        // SAFETY: n <= MAX_PARTS.
        unsafe { self.parts.get_unchecked(..n) }
    }

    /// Returns the initialized filesystem header prefix.
    pub fn filesystems(&self) -> &[FileSys] {
        &self.fs[..self.num_fs.min(MAX_FS)]
    }

    /// DOS environment packet consumed by expansion.library MakeDosNode.
    pub fn dos_envec(&self, index: usize) -> Option<[u32; 17]> {
        let p = self.parts().get(index)?;
        if self.block_bytes == 0 || self.block_bytes % 4 != 0 || self.heads == 0 || self.sectors == 0 {
            return None;
        }
        Some([
            16, self.block_bytes / 4, 0, self.heads, 1, self.sectors, 2, 0, 0,
            p.low_cyl, p.high_cyl, if p.num_buffers == 0 { 30 } else { p.num_buffers }, 0,
            p.maxtransfer, p.mask, p.boot_pri as u32, p.dos_type,
        ])
    }

    /// Changes an embedded handler's DosType without changing its load image.
    pub fn set_filesystem_type(&mut self, index: usize, dos_type: u32) -> i32 {
        if index >= self.num_fs.min(MAX_FS) { return ERR_RANGE; }
        if self.filesystems().iter().enumerate()
            .any(|(i, fs)| i != index && fs.dos_type == dos_type) {
            return ERR_DUP_FS;
        }
        self.fs[index].dos_type = dos_type;
        dostype_name(&mut self.fs[index].name, dos_type);
        OK
    }


    /// Copies a validated handler image into RDB-owned segment memory.
    pub fn add_filesystem_image(
        &mut self,
        d: &mut dyn Disk,
        image: &[u8],
        name: &[u8],
        dos_type: u32,
        version: u32,
    ) -> i32 {
        if !amiga_hunk::has_hunk_header(image)
            || image.is_empty()
            || image.len() > MAX_FS_IMAGE_BYTES
            || name.is_empty()
            || name.len() >= NAME_LEN
            || name.contains(&0)
            || dos_type == 0
        {
            return ERR_BAD_IMAGE;
        }
        let mut fs = FileSys::zeroed();
        fs.dos_type = dos_type;
        fs.version = version;
        fs.patch_flags = FS_PATCH_DEFAULT;
        fs.dn_stack = 4096;
        fs.dn_pri = 10;
        fs.dn_globalvec = u32::MAX;
        fs.name[..name.len()].copy_from_slice(name);
        fs.source = FS_FILE;
        self.push_filesystem(d, &fs, image, FS_FILE)
    }

    /// Preserves handler fields while copying an embedded filesystem from another disk.
    pub fn copy_filesystem(&mut self, d: &mut dyn Disk, source: &FileSys) -> i32 {
        if source.seg().is_empty() || !amiga_hunk::has_hunk_header(source.seg()) {
            return ERR_BAD_IMAGE;
        }
        self.push_filesystem(d, source, source.seg(), FS_COPIED)
    }

    fn push_filesystem(&mut self, d: &mut dyn Disk, source: &FileSys, image: &[u8], kind: u8) -> i32 {
        if self.num_fs >= MAX_FS {
            return ERR_TOO_MANY;
        }
        if self.filesystems().iter().any(|fs| fs.dos_type == source.dos_type) {
            return ERR_DUP_FS;
        }
        let Ok(len) = u32::try_from(image.len()) else { return ERR_BAD_IMAGE };
        let data = d.seg_alloc(len);
        if data.is_null() {
            return ERR_IO;
        }
        // SAFETY: d.seg_alloc returned len writable bytes; source slice remains live.
        unsafe { ptr::copy_nonoverlapping(image.as_ptr(), data, image.len()) };
        let target = &mut self.fs[self.num_fs];
        // SAFETY: FileSys has no Drop and target is outside live prefix.
        unsafe { ptr::copy_nonoverlapping(source, target, 1) };
        target.seg_data = data;
        target.seg_len = len;
        target.source = kind;
        target.has_raw = false;
        self.num_fs += 1;
        self.num_fs as i32 - 1
    }

    /// Removes a filesystem header and frees its segment via `d`.
    ///
    /// Returns [`ERR_RANGE`] for an invalid index; does not write the disk.
    pub fn remove_filesystem(&mut self, d: &mut dyn Disk, index: usize) -> i32 {
        if index >= self.num_fs.min(MAX_FS) {
            return ERR_RANGE;
        }
        // SAFETY: selected buffer belongs to this disk's segment allocator.
        unsafe { d.seg_free(self.fs[index].seg_data) };
        let remaining = self.num_fs - index - 1;
        // SAFETY: FileSys has no Drop; overlapping copy moves ownership left.
        unsafe {
            ptr::copy(self.fs.as_ptr().add(index + 1), self.fs.as_mut_ptr().add(index), remaining);
            ptr::write_bytes(self.fs.as_mut_ptr().add(self.num_fs - 1), 0, 1);
        }
        self.num_fs -= 1;
        OK
    }

    fn name_taken(&self, name: &[u8], skip: usize) -> bool {
        self.parts().iter().enumerate().any(|(i, p)| i != skip && name_eq(&p.name, name))
    }

    /// Shared guards of the add_* family.
    fn check_new(&self, name: &[u8]) -> i32 {
        if self.num_parts >= MAX_PARTS {
            ERR_TOO_MANY
        } else if bad_name(name) {
            ERR_BAD_NAME
        } else if self.name_taken(name, usize::MAX) {
            ERR_DUP_NAME
        } else {
            OK
        }
    }

    /// Shared guards of the edit-by-index family.
    fn check_edit(&self, index: usize, name: &[u8]) -> i32 {
        if index >= self.parts().len() {
            ERR_RANGE
        } else if bad_name(name) {
            ERR_BAD_NAME
        } else if self.name_taken(name, index) {
            ERR_DUP_NAME
        } else {
            OK
        }
    }

    /// Append without validating. Caller has checked capacity via `check_new`.
    fn push(&mut self, name: &[u8], low: u32, high: u32, dos_type: u32) {
        let n = self.num_parts.min(MAX_PARTS - 1);
        let p = &mut self.parts[n];
        copy_name(&mut p.name, name);
        p.low_cyl = low;
        p.high_cyl = high;
        p.dos_type = dos_type;
        p.num_buffers = 30;
        p.boot_pri = 0;
        p.bootable = false;
        p.flags = 0;
        p.maxtransfer = DEFAULT_MAXTRANSFER;
        p.mask = DEFAULT_MASK;
        p.has_raw = false;
        self.num_parts = n + 1;
    }

    fn push_validated(&mut self, name: &[u8], low: u32, high: u32, dos_type: u32) -> i32 {
        self.push(name, low, high, dos_type);
        if self.validate() != OK {
            self.num_parts -= 1;
            return ERR_OVERLAP;
        }
        self.num_parts as i32 - 1
    }

    #[inline(never)]
    /// Returns the largest free inclusive cylinder range, or `None` if full.
    pub fn largest_free_gap(&self) -> Option<(u32, u32)> {
        let (mut cur, mut best, mut best_len) = (self.lo_cyl, (0, 0), 0);
        while cur <= self.hi_cyl {
            let mut next = self.hi_cyl.wrapping_add(1);
            let mut covering = None;
            for p in self.parts() {
                if p.low_cyl <= cur && cur <= p.high_cyl {
                    covering = Some(p.high_cyl);
                    break;
                }
                if p.low_cyl > cur && p.low_cyl < next {
                    next = p.low_cyl;
                }
            }
            if let Some(high) = covering {
                next = high.wrapping_add(1);
            } else {
                let end = next.saturating_sub(1).min(self.hi_cyl);
                if end >= cur && (end - cur).wrapping_add(1) > best_len {
                    best_len = (end - cur).wrapping_add(1);
                    best = (cur, end);
                }
            }
            if next <= cur {
                break; // cylinder + 1 wrapped; C loops forever here
            }
            cur = next;
        }
        if best_len == 0 { None } else { Some(best) }
    }

    #[inline(never)]
    /// Adds a partition starting at `start`, rounding `size_mb` to cylinders.
    ///
    /// Returns the new index or a negative `ERR_*` code. The model stays
    /// unchanged if the name, capacity, or overlap checks fail.
    pub fn add_partition_at(&mut self, name: &[u8], start: u32, size_mb: u32, dos: u32) -> i32 {
        let c = self.check_new(name);
        if c != OK {
            return c;
        }
        let cyls = mb_to_cyls(size_mb, self.cyl_blocks, self.block_bytes);
        let end = start.wrapping_add(cyls).wrapping_sub(1);
        if start < self.lo_cyl || end > self.hi_cyl {
            return ERR_NO_SPACE;
        }
        self.push_validated(name, start, end, dos)
    }

    #[inline(never)]
    /// Changes a partition's name, DosType, and size in mebibytes.
    ///
    /// Its first cylinder stays fixed. An invalid edit restores the old
    /// partition and returns a negative `ERR_*` code.
    pub fn set_partition(&mut self, index: usize, name: &[u8], size_mb: u32, dos: u32) -> i32 {
        let c = self.check_edit(index, name);
        if c != OK {
            return c;
        }
        let cyls = mb_to_cyls(size_mb, self.cyl_blocks, self.block_bytes);
        let hi_cyl = self.hi_cyl;
        let p = &mut self.parts[index & (MAX_PARTS - 1)];
        let saved = *p;
        copy_name(&mut p.name, name);
        p.dos_type = dos;
        p.high_cyl = p.low_cyl.wrapping_add(cyls).wrapping_sub(1);
        let v = if p.high_cyl > hi_cyl { ERR_NO_SPACE } else { self.validate() };
        if v != OK {
            self.parts[index & (MAX_PARTS - 1)] = saved;
        }
        v
    }

    #[inline(never)]
    /// Changes a partition's inclusive cylinder bounds.
    ///
    /// Restores the old bounds when validation fails.
    pub fn resize_cyl(&mut self, index: usize, low: u32, high: u32) -> i32 {
        if index >= self.parts().len() || low > high {
            return ERR_RANGE;
        }
        let p = &mut self.parts[index & (MAX_PARTS - 1)];
        let saved = (p.low_cyl, p.high_cyl);
        (p.low_cyl, p.high_cyl) = (low, high);
        let v = self.validate();
        if v != OK {
            let p = &mut self.parts[index & (MAX_PARTS - 1)];
            (p.low_cyl, p.high_cyl) = saved;
        }
        v
    }

    #[inline(never)]
    /// Returns the next partition's starting cylinder after `index`.
    ///
    /// Returns `hi_cyl + 1` when no later partition exists.
    pub fn gap_end_after(&self, index: usize) -> u32 {
        let mut end = self.hi_cyl.wrapping_add(1);
        if let Some(cur) = self.parts().get(index) {
            for (j, p) in self.parts().iter().enumerate() {
                if j != index && p.low_cyl > cur.high_cyl && p.low_cyl < end {
                    end = p.low_cyl;
                }
            }
        }
        end
    }

    #[inline(never)]
    /// Returns the first free cylinder before partition `index`.
    ///
    /// Returns `lo_cyl` when no earlier partition exists.
    pub fn gap_start_before(&self, index: usize) -> u32 {
        let mut start = self.lo_cyl;
        if let Some(cur) = self.parts().get(index) {
            for (j, p) in self.parts().iter().enumerate() {
                if j != index && p.high_cyl < cur.low_cyl && p.high_cyl.wrapping_add(1) > start {
                    start = p.high_cyl.wrapping_add(1);
                }
            }
        }
        start
    }

    #[inline(never)]
    /// Adds a partition over inclusive cylinder range `start..=end`.
    ///
    /// Returns the new index or a negative `ERR_*` code.
    pub fn add_partition_cyl(&mut self, name: &[u8], start: u32, end: u32, dos: u32) -> i32 {
        let c = self.check_new(name);
        if c != OK {
            return c;
        }
        if end < start {
            return ERR_RANGE;
        }
        if start < self.lo_cyl || end > self.hi_cyl {
            return ERR_NO_SPACE;
        }
        self.push_validated(name, start, end, dos)
    }

    #[inline(never)]
    /// Changes a partition name and DosType without resizing it.
    ///
    /// Returns [`OK`] or a negative `ERR_*` code.
    pub fn rename_partition(&mut self, index: usize, name: &[u8], dos: u32) -> i32 {
        let c = self.check_edit(index, name);
        if c != OK {
            return c;
        }
        let p = &mut self.parts[index & (MAX_PARTS - 1)];
        copy_name(&mut p.name, name);
        p.dos_type = dos;
        OK
    }

    /// Applies a partition edit and restores the old fields if validation fails.
    pub fn edit_partition(&mut self, index: usize, edit: impl FnOnce(&mut Partition)) -> Result<(), RdbError> {
        let Some(part) = self.parts.get_mut(index).filter(|_| index < self.num_parts) else {
            return Err(RdbError(ERR_RANGE));
        };
        let saved = *part;
        edit(part);
        let result = self.validate();
        if result != OK {
            self.parts[index] = saved;
            return Err(RdbError(result));
        }
        Ok(())
    }

    /// Lowest unused "DH<n>", n < 1000; returns the length written.
    fn next_dh_name(&self, out: &mut [u8; 6]) -> usize {
        let mut len = 0;
        let mut n = 0u32;
        while n < 1000 {
            out[0] = b'D';
            out[1] = b'H';
            let digits = if n > 99 { 3 } else if n > 9 { 2 } else { 1 };
            let (mut v, mut i) = (n, digits);
            while i > 0 {
                out[1 + i] = b'0' + (v % 10) as u8;
                v /= 10;
                i -= 1;
            }
            len = 2 + digits;
            // SAFETY: len <= 5 < out.len().
            if !self.name_taken(unsafe { out.get_unchecked(..len) }, usize::MAX) {
                break;
            }
            n += 1;
        }
        len
    }

    #[inline(never)]
    /// Splits inclusive cylinder range `lo..=hi` into `count` partitions.
    ///
    /// New names use the first unused `DH<n>` values. Returns [`OK`] or a
    /// negative `ERR_*` code; partitions added by a failed split are removed.
    pub fn split_range(&mut self, lo: u32, hi: u32, count: i32, dos: u32) -> i32 {
        let before = self.num_parts;
        if count < 1 {
            return ERR_RANGE;
        }
        if count > MAX_PARTS as i32 - before as i32 {
            return ERR_TOO_MANY;
        }
        if hi < lo || lo < self.lo_cyl || hi > self.hi_cyl {
            return ERR_RANGE;
        }
        let span = (hi - lo).wrapping_add(1);
        let c = count as u32;
        if c > span {
            return ERR_NO_SPACE;
        }
        let mut i = 0;
        while i < c {
            let s = lo.wrapping_add(span.wrapping_mul(i) / c);
            let e = lo.wrapping_add(span.wrapping_mul(i + 1) / c).wrapping_sub(1);
            let mut name = [0u8; 6];
            let len = self.next_dh_name(&mut name);
            // SAFETY: len <= 5.
            let name = unsafe { name.get_unchecked(..len) };
            if self.add_partition_cyl(name, s, e, dos) < 0 {
                self.num_parts = before;
                return ERR_NO_SPACE;
            }
            i += 1;
        }
        OK
    }

    #[inline(never)]
    /// Replaces all partitions with `count` equal-sized partitions.
    ///
    /// Existing partitions are cleared before splitting. Check the returned
    /// `ERR_*` code before saving; a failed split may leave no partitions.
    pub fn split_equal(&mut self, count: i32, dos: u32) -> i32 {
        if count < 1 || count > MAX_PARTS as i32 {
            return ERR_RANGE;
        }
        self.num_parts = 0;
        self.split_range(self.lo_cyl, self.hi_cyl, count, dos)
    }

    #[inline(never)]
    /// Appends a partition after the last existing partition.
    ///
    /// Rounds `size_mb` to whole cylinders and returns [`OK`] or a negative
    /// `ERR_*` code. Does not search earlier free gaps.
    pub fn add_partition(&mut self, name: &[u8], size_mb: u32, dos: u32) -> i32 {
        let c = self.check_new(name);
        if c != OK {
            return c;
        }
        let mut start = self.lo_cyl;
        for p in self.parts() {
            if p.high_cyl.wrapping_add(1) > start {
                start = p.high_cyl.wrapping_add(1);
            }
        }
        let cyls = mb_to_cyls(size_mb, self.cyl_blocks, self.block_bytes);
        let end = start.wrapping_add(cyls).wrapping_sub(1);
        if start > self.hi_cyl || end > self.hi_cyl {
            return ERR_NO_SPACE;
        }
        self.push(name, start, end, dos);
        OK
    }

    #[inline(never)]
    /// Deletes partition `index` from the model and compacts the table.
    ///
    /// Returns [`ERR_RANGE`] when the index is outside the live prefix.
    pub fn delete_partition(&mut self, index: usize) -> i32 {
        let n = self.parts().len();
        if index >= n {
            return ERR_RANGE;
        }
        let base = self.parts.as_mut_ptr();
        let mut i = index;
        while i + 1 < n {
            // SAFETY: i + 1 < n <= MAX_PARTS. A forward copy avoids pulling in memmove.
            unsafe { *base.add(i) = *base.add(i + 1) };
            i += 1;
        }
        self.num_parts = n - 1;
        OK
    }

    #[inline(never)]
    /// Checks partition bounds, names, and overlaps without disk I/O.
    ///
    /// Returns [`OK`] or the first negative `ERR_*` code found.
    pub fn validate(&self) -> i32 {
        let parts = self.parts();
        let mut i = 0;
        while i < parts.len() {
            let a = &parts[i];
            if a.low_cyl < self.lo_cyl || a.high_cyl > self.hi_cyl {
                return ERR_NO_SPACE;
            }
            if a.low_cyl > a.high_cyl {
                return ERR_RANGE;
            }
            if a.name[0] == 0 {
                return ERR_BAD_NAME;
            }
            let mut j = i + 1;
            while j < parts.len() {
                let b = &parts[j];
                if name_eq(&a.name, &b.name) {
                    return ERR_DUP_NAME;
                }
                if a.low_cyl <= b.high_cyl && b.low_cyl <= a.high_cyl {
                    return ERR_OVERLAP;
                }
                j += 1;
            }
            i += 1;
        }
        OK
    }

    fn write_part(&self, b: &mut Block, p: &Partition, next: u32) {
        let src = (p as *const Partition).cast::<u32>();
        if p.has_raw {
            *b = p.raw;
            put(b, 16, next);
        } else {
            start_block(b, ID_PART, SUMMED, next);
            let head = [16, self.block_bytes / 4, 0, self.heads, 1, self.sectors, 2];
            // SAFETY: seven longs fit at ENV.
            unsafe { put_longs(b, ENV, head.as_ptr(), 7) };
        }
        put(b, 20, (p.flags & !PBFF_BOOTABLE) | p.bootable as u32);
        if !p.has_raw || !bstr_matches(b, &p.name) {
            write_bstr(b, &p.name);
        }
        let mut table = be(b, ENV) as usize;
        let mut i = 0;
        let mut grow = false;
        while i < 7 {
            // SAFETY: Partition is repr(C) with seven leading longs.
            grow |= ENV_IDX[i] as usize > table && unsafe { src.add(i).read() } != ENV_DEF[i];
            i += 1;
        }
        if grow {
            // Newly declared slots must not expose whatever the old table left there.
            let mut j = table + 1;
            while j <= 16 {
                put(b, ENV + j * 4, 0);
                j += 1;
            }
            table = 16;
            put(b, ENV, 16);
        }
        i = 0;
        while i < 7 {
            let idx = ENV_IDX[i] as usize;
            if idx <= table {
                // SAFETY: as above.
                put(b, ENV + idx * 4, unsafe { src.add(i).read() });
            }
            i += 1;
        }
        set_checksum(b, be(b, 4), 8);
    }

    fn write_rdsk(&self, b: &mut Block, high: u32) {
        let n = self.parts().len() as u32;
        let first = self.rdsk_block + 1;
        if self.has_raw {
            *b = self.rdsk_raw;
            // Parse normalizes a zero BlockBytes/CylBlocks; keep the zero on disk.
            if be(b, 16) != 0 || self.block_bytes != BLOCK_BYTES {
                put(b, 16, self.block_bytes);
            }
            if be(b, 144) != 0 || self.cyl_blocks != self.heads.wrapping_mul(self.sectors) {
                put(b, 144, self.cyl_blocks);
            }
            put(b, 64, self.cylinders);
            put(b, 68, self.sectors);
            put(b, 72, self.heads);
            put(b, 128, self.rdb_blocks_lo);
            put(b, 132, self.rdb_blocks_hi);
            put(b, 136, self.lo_cyl);
            put(b, 140, self.hi_cyl);
        } else {
            start_block(b, ID_RDSK, SUMMED, self.block_bytes);
            let this = (self as *const Self).cast::<u32>();
            // SAFETY: Model is repr(C); both runs are consecutive u32 fields.
            unsafe {
                put_longs(b, 64, this, 3);
                put_longs(b, 128, this.byte_add(RUN_128), 5);
            }
            put(b, 76, 1);
            put(b, 80, self.cylinders);
            put(b, 96, self.cylinders);
            put(b, 100, self.cylinders);
            put(b, 104, 3);
        }
        put(b, 24, self.bad_block_list);
        put(b, 28, if n > 0 { first } else { NULL_BLOCK });
        put(b, 32, if self.num_fs > 0 { first + n } else { NULL_BLOCK });
        put(b, 36, self.drive_init);
        put(b, 152, high);
        set_checksum(b, be(b, 4), 8);
    }

    /// Forget everything read from disk so Save rebuilds blocks the way C does.
    /// This also drops the chain pointers and the incomplete-parse refusal.
    pub fn forget_disk_state(&mut self) {
        self.has_raw = false;
        self.incomplete = false;
        self.rdsk_block = 0;
        self.bad_block_list = NULL_BLOCK;
        self.drive_init = NULL_BLOCK;
        for p in self.parts.iter_mut() {
            p.has_raw = false;
        }
        for f in self.fs.iter_mut() {
            f.has_raw = false;
        }
    }

    #[inline(never)]
    /// Writes RDSK, PART, FSHD, and LSEG blocks to `d`.
    ///
    /// Validates partitions and retained chains before writing. Returns
    /// [`OK`] or a negative `ERR_*` code. A write failure can leave a partial
    /// metadata update; callers should preserve a backup before editing disks.
    pub fn serialize(&self, d: &mut dyn Disk) -> i32 {
        let v = self.validate();
        if v != OK {
            return v;
        }
        let nparts = self.parts().len() as u32;
        if self.incomplete {
            return ERR_INCOMPLETE;
        }
        let rdsk = self.rdsk_block;
        let mut high = rdsk.wrapping_add(nparts);
        for fs in self.filesystems() {
            high = high.wrapping_add(1).wrapping_add(lseg_block_count(fs.seg_len));
        }
        if (self.num_fs > 0 || self.has_raw) && high > self.rdb_blocks_hi {
            return ERR_NO_RDB_SPACE;
        }
        let mut b = Block::ZERO;
        // Port-only: prove retained chains survive before the first write.
        let c = check_chain(d, self.bad_block_list, ID_BADB, rdsk, high, &mut b);
        if c != OK {
            return c;
        }
        let c = check_chain(d, self.drive_init, ID_LSEG, rdsk, high, &mut b);
        if c != OK {
            return c;
        }

        self.write_rdsk(&mut b, high);
        if d.write(rdsk, &b) {
            return ERR_IO;
        }
        for (i, p) in self.parts().iter().enumerate() {
            let i = i as u32;
            let at = rdsk + 1 + i;
            self.write_part(&mut b, p, if i + 1 < nparts { at + 1 } else { NULL_BLOCK });
            if d.write(at, &b) {
                return ERR_IO;
            }
        }

        let mut cur = rdsk + 1 + nparts;
        let count = self.filesystems().len();
        for (i, fs) in self.filesystems().iter().enumerate() {
            let nseg = lseg_block_count(fs.seg_len);
            let fshd = cur;
            cur = cur.wrapping_add(1 + nseg);
            let next = if i + 1 < count { cur } else { NULL_BLOCK };
            let first = if nseg != 0 { fshd + 1 } else { NULL_BLOCK };
            if fs.has_raw {
                b = fs.raw;
                put(&mut b, 16, next);
            } else {
                start_block(&mut b, ID_FSHD, SUMMED, next);
            }
            // SAFETY: FileSys is repr(C) with ten leading longs matching offsets 32..72.
            unsafe { put_longs(&mut b, 32, (fs as *const FileSys).cast(), 10) };
            // A strict boot loader only binds the handler with SegList set.
            put(&mut b, 40, fs.patch_flags | if first != 0 { 0x80 } else { 0 });
            put(&mut b, 72, first);
            put(&mut b, 76, fs.dn_globalvec);
            set_checksum(&mut b, SUMMED, 8);
            if d.write(fshd, &b) {
                return ERR_IO;
            }
            let (mut s, mut off) = (0, 0u32);
            while s < nseg {
                let blk = fshd + 1 + s;
                let chunk = (fs.seg_len - off).min(LSEG_PAYLOAD);
                let longs = 5 + (chunk + 3) / 4;
                start_block(&mut b, ID_LSEG, longs, if s + 1 < nseg { blk + 1 } else { NULL_BLOCK });
                // SAFETY: off + chunk <= seg_len (FileSys contract); chunk <= 492.
                unsafe {
                    ptr::copy_nonoverlapping(fs.seg_data.add(off as usize), b.as_mut_ptr().add(20), chunk as usize);
                }
                set_checksum(&mut b, longs, 8);
                if d.write(blk, &b) {
                    return ERR_IO;
                }
                off += chunk;
                s += 1;
            }
        }
        OK
    }

    /// Reads the FSHD chain into `fs`, reusing the caller's block buffer.
    fn read_fshd_chain(&mut self, d: &mut dyn Disk, mut fshd: u32, b: &mut Block) -> i32 {
        let mut guard = 0;
        while fshd != NULL_BLOCK && fshd != 0 && self.num_fs < MAX_FS {
            guard += 1;
            if guard >= 64 {
                break;
            }
            if d.read(fshd, b) {
                return ERR_IO;
            }
            if be(b, 0) != ID_FSHD || !checksum_ok(b, SUMMED) {
                break;
            }
            let fs = &mut self.fs[self.num_fs & (MAX_FS - 1)];
            // SAFETY: all-zero is a valid FileSys.
            unsafe { ptr::write_bytes(fs as *mut FileSys, 0, 1) };
            // SAFETY: as in serialize.
            unsafe { get_longs(b, 32, (fs as *mut FileSys).cast(), 10) };
            fs.dn_globalvec = be(b, 76);
            fs.source = FS_EMBEDDED;
            dostype_name(&mut fs.name, fs.dos_type);
            fs.raw = *b;
            fs.has_raw = true;
            let next_fshd = be(b, 16);
            let mut seg = be(b, 72);

            let (mut buf, mut cap, mut off, mut g, mut ok) = (ptr::null_mut::<u8>(), 0u32, 0u32, 0, true);
            while seg != NULL_BLOCK && seg != 0 {
                g += 1;
                if g >= CHAIN_GUARD {
                    ok = false; // C accepts the truncated image here
                    break;
                }
                if d.read(seg, b) {
                    // SAFETY: buf is null or ours.
                    unsafe { d.seg_free(buf) };
                    return ERR_IO;
                }
                if be(b, 0) != ID_LSEG || !checksum_ok(b, be(b, 4)) {
                    ok = false;
                    break;
                }
                let summed = be(b, 4);
                let n = if summed >= 5 { ((summed - 5) * 4).min(LSEG_PAYLOAD) } else { 0 };
                if n != 0 {
                    if off + n > cap {
                        let mut nc = if cap != 0 { cap } else { 4096 };
                        while nc < off + n {
                            nc <<= 1;
                        }
                        let nb = d.seg_alloc(nc);
                        if nb.is_null() {
                            // SAFETY: buf is null or ours.
                            unsafe { d.seg_free(buf) };
                            return ERR_IO;
                        }
                        if !buf.is_null() {
                            // SAFETY: both hold at least `off` bytes.
                            unsafe {
                                ptr::copy_nonoverlapping(buf, nb, off as usize);
                                d.seg_free(buf);
                            }
                        }
                        buf = nb;
                        cap = nc;
                    }
                    // SAFETY: off + n <= cap; n <= 492 from offset 20.
                    unsafe { ptr::copy_nonoverlapping(b.as_ptr().add(20), buf.add(off as usize), n as usize) };
                    off += n;
                }
                seg = be(b, 16);
            }
            if ok {
                fs.seg_data = buf;
                fs.seg_len = off;
                self.num_fs += 1;
            } else {
                // SAFETY: buf is null or ours.
                unsafe { d.seg_free(buf) };
                self.incomplete = true;
            }
            fshd = next_fshd;
        }
        if fshd != NULL_BLOCK && fshd != 0 {
            self.incomplete = true;
        }
        OK
    }

    /// Releases every parsed `seg_data`. Do not call for caller-owned segments.
    #[inline(never)]
    pub fn free_segments(&mut self, d: &mut dyn Disk) {
        let n = self.num_fs.min(MAX_FS);
        let mut i = 0;
        while i < n {
            let fs = &mut self.fs[i];
            // SAFETY: seg_data is null or came from this disk's seg_alloc.
            unsafe { d.seg_free(fs.seg_data) };
            fs.seg_data = ptr::null_mut();
            i += 1;
        }
        self.num_fs = 0;
    }

    #[inline(never)]
    /// Reads the first valid RDSK and its partition and filesystem chains.
    ///
    /// Returns [`OK`], [`ERR_NO_RDB`], or [`ERR_IO`]. Invalid or truncated
    /// chains set [`Self::incomplete`], causing a later save to fail with
    /// [`ERR_INCOMPLETE`] instead of silently discarding unread metadata.
    /// Parsed filesystem segments must later be released with
    /// [`Self::free_segments`], or managed through [`RdbSession`].
    pub fn parse(&mut self, d: &mut dyn Disk) -> i32 {
        let mut b = Block::ZERO;
        self.clear();
        self.incomplete = true; // until both chains have been read to their end
        let found = find_rdsk(d, &mut b);
        if found < 0 {
            return if found == -1 { ERR_NO_RDB } else { ERR_IO };
        }
        self.rdsk_block = found as u32;
        self.rdsk_raw = b;
        self.has_raw = true;
        self.block_bytes = match be(&b, 16) {
            0 => BLOCK_BYTES,
            v => v,
        };
        let this = (self as *mut Self).cast::<u32>();
        // SAFETY: Model is repr(C); both runs are consecutive u32 fields.
        unsafe {
            get_longs(&b, 64, this, 3);
            get_longs(&b, 128, this.byte_add(RUN_128), 5);
        }
        if self.cyl_blocks == 0 {
            self.cyl_blocks = self.heads.wrapping_mul(self.sectors);
        }
        self.bad_block_list = be(&b, 24);
        self.drive_init = be(&b, 36);
        let mut part = be(&b, 28);
        let fshd = be(&b, 32);

        while part != NULL_BLOCK && part != 0 && self.num_parts < MAX_PARTS {
            if d.read(part, &mut b) {
                return ERR_IO;
            }
            if be(&b, 0) != ID_PART || !checksum_ok(&b, be(&b, 4)) {
                break;
            }
            let p = &mut self.parts[self.num_parts & (MAX_PARTS - 1)];
            self.num_parts += 1;
            let len = (b[36] as usize).min(NAME_LEN - 1);
            let mut i = 0;
            while i < len {
                p.name[i] = b[37 + i];
                i += 1;
            }
            p.name[len] = 0;
            let ts = be(&b, ENV);
            let dst = (p as *mut Partition).cast::<u32>();
            let mut e = 0;
            while e < 7 {
                let idx = ENV_IDX[e] as usize;
                let v = if idx as u32 <= ts { be(&b, ENV + idx * 4) } else { ENV_DEF[e] };
                // SAFETY: Partition is repr(C) with seven leading longs.
                unsafe { dst.add(e).write(v) };
                e += 1;
            }
            p.flags = be(&b, 20);
            p.bootable = p.flags & PBFF_BOOTABLE != 0;
            p.raw = b;
            p.has_raw = true;
            part = be(&b, 16);
        }
        self.incomplete = part != NULL_BLOCK && part != 0;
        let rc = self.read_fshd_chain(d, fshd, &mut b);
        if rc != OK {
            self.incomplete = true;
        }
        rc
    }
}
