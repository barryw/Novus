//! Behaviour tests, including golden blocks emitted by the original C code.
use amiga_core::rdb::*;

const FFS: u32 = DOSTYPE_FFS_INTL;
const RAM_BLOCKS: usize = 4096;

struct Ram(Vec<Block>);
impl Ram {
    fn new() -> Self { Ram(vec![Block::ZERO; RAM_BLOCKS]) }
}
impl Disk for Ram {
    fn read(&mut self, b: u32, buf: &mut Block) -> bool {
        match self.0.get(b as usize) { Some(s) => { *buf = *s; false } None => true }
    }
    fn write(&mut self, b: u32, buf: &Block) -> bool {
        match self.0.get_mut(b as usize) { Some(s) => { *s = *buf; false } None => true }
    }
    fn seg_alloc(&mut self, n: u32) -> *mut u8 {
        Box::leak(vec![0u8; n.max(1) as usize].into_boxed_slice()).as_mut_ptr()
    }
    unsafe fn seg_free(&mut self, _: *mut u8) {} // ponytail: test heap leaks by design
}

fn g32(b: &Block, o: usize) -> u32 { u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }
fn p32(b: &mut Block, o: usize, v: u32) { b[o..o + 4].copy_from_slice(&v.to_be_bytes()); }
fn model(c: u32, h: u32, s: u32) -> Box<Model> {
    let mut m = Box::new(Model::zeroed());
    m.init(c, h, s);
    m
}
fn name(p: &Partition) -> &[u8] {
    let n = p.name.iter().position(|&c| c == 0).unwrap();
    &p.name[..n]
}
fn fake_seg(n: u32) -> *mut u8 {
    let v = Box::leak(vec![0u8; n.max(4) as usize].into_boxed_slice());
    v[..4].copy_from_slice(&[0, 0, 3, 0xF3]);
    for i in 4..n as usize { v[i] = (i as u32).wrapping_mul(7).wrapping_add(1) as u8; }
    v.as_mut_ptr()
}
fn with_fs(m: &mut Model, dos: u32, len: u32) {
    m.num_fs = 1;
    m.fs[0].dos_type = dos;
    unsafe { m.fs[0].set_seg(fake_seg(len), len) };
}

#[test]
fn filesystem_image_add_copy_remove() {
    let mut disk = Ram::new();
    let mut source = model(996, 16, 63);
    let image = b"\0\0\x03\xf3handler";
    assert_eq!(source.add_filesystem_image(&mut disk, b"bad", b"PFS", 0x50465303, 0), ERR_BAD_IMAGE);
    assert_eq!(source.add_filesystem_image(&mut disk, image, b"PFS", 0x50465303, 0x10002), 0);
    assert_eq!(source.filesystems()[0].seg(), image);
    assert_eq!(source.filesystems()[0].source, FS_FILE);
    assert_eq!(source.filesystems()[0].patch_flags, FS_PATCH_DEFAULT);
    assert_eq!(source.add_filesystem_image(&mut disk, image, b"PFS2", 0x50465303, 0), ERR_DUP_FS);
    let mut copied = model(996, 16, 63);
    assert_eq!(copied.copy_filesystem(&mut disk, &source.filesystems()[0]), 0);
    assert_eq!(copied.filesystems()[0].seg(), image);
    assert_eq!(copied.filesystems()[0].source, FS_COPIED);
    assert_eq!(copied.remove_filesystem(&mut disk, 0), OK);
    assert!(copied.filesystems().is_empty());
    assert_eq!(copied.remove_filesystem(&mut disk, 0), ERR_RANGE);
    source.free_segments(&mut disk);
}

#[test]
fn filesystem_image_serialization_pads_last_longword() {
    let mut disk = Ram::new();
    let mut source = model(996, 16, 63);
    let image = b"\0\0\x03\xf3handler";
    assert_eq!(source.add_filesystem_image(&mut disk, image, b"PFS", 0x50465303, 0x10002), 0);
    assert_eq!(source.serialize(&mut disk), OK);
    let mut saved = Box::new(Model::zeroed());
    assert_eq!(saved.parse(&mut disk), OK);
    assert_eq!(saved.filesystems()[0].seg(), b"\0\0\x03\xf3handler\0");
    source.free_segments(&mut disk);
    saved.free_segments(&mut disk);
}

#[test]
fn filesystem_type_change_checks_duplicates_and_range() {
    let mut m = model(996, 16, 63);
    m.num_fs = 2;
    m.fs[0].dos_type = 0x50465303;
    m.fs[1].dos_type = 0x53465302;
    assert_eq!(m.set_filesystem_type(0, 0x53465302), ERR_DUP_FS);
    assert_eq!(m.filesystems()[0].dos_type, 0x50465303);
    assert_eq!(m.set_filesystem_type(2, FFS), ERR_RANGE);
    assert_eq!(m.set_filesystem_type(0, FFS), OK);
    assert_eq!(m.filesystems()[0].dos_type, FFS);
    assert_eq!(&m.filesystems()[0].name[..5], b"DOS\\3");
}

#[test]
fn common_dos_type_names() {
    assert_eq!(parse_dos_type("DOS0"), Some(0x444F5300));
    assert_eq!(parse_dos_type("dos7"), Some(0x444F5307));
    assert_eq!(parse_dos_type("FFS"), Some(DOSTYPE_FFS_INTL));
    assert_eq!(parse_dos_type("PFS3"), Some(0x50465303));
    assert_eq!(parse_dos_type("0x53465302"), Some(0x53465302));
    for invalid in ["DOS8", "DOS", "-1", "123", "0x123456789", "0xGGGGGGGG"] {
        assert_eq!(parse_dos_type(invalid), None);
    }
}

#[test]
fn partition_edit_restores_invalid_changes() {
    let mut m = model(996, 16, 63);
    assert_eq!(m.add_partition_cyl(b"DH0", 2, 99, FFS), 0);
    assert_eq!(m.add_partition_cyl(b"DH1", 100, 199, FFS), 1);
    assert_eq!(m.edit_partition(1, |part| part.low_cyl = 99), Err(RdbError(ERR_OVERLAP)));
    assert_eq!(m.parts()[1].low_cyl, 100);
    assert_eq!(m.edit_partition(1, |part| part.flags |= PBFF_NOMOUNT), Ok(()));
    assert_ne!(m.parts()[1].flags & PBFF_NOMOUNT, 0);
}

#[test]
fn checksum() {
    let mut b = Block::ZERO;
    p32(&mut b, 0, 0x5244534B);
    p32(&mut b, 4, 64);
    set_checksum(&mut b, 64, 8);
    assert!(checksum_ok(&b, 64));
    b[20] ^= 0xFF;
    assert!(!checksum_ok(&b, 64));
}

#[test]
fn checksum_rejects_oversized_summed_longs() {
    // C reads past the 512-byte buffer here; the port must refuse instead.
    let b = Block::ZERO;
    assert!(checksum_ok(&b, 128));
    assert!(!checksum_ok(&b, 129));
    assert!(!checksum_ok(&b, u32::MAX));
}

#[test]
fn geometry() {
    assert_eq!(mb_to_cyls(200, 1008, 512), 407);
    assert_eq!(cyls_to_mb(407, 1008, 512), 200);
    assert_eq!(mb_to_cyls(1024, 1008, 512), 2081);
    assert!(mb_to_cyls(2048, 1008, 512) >= 2081);
}

#[test]
fn init_model() {
    let m = model(996, 16, 63);
    assert_eq!((m.cylinders, m.heads, m.sectors, m.block_bytes), (996, 16, 63, 512));
    assert_eq!((m.cyl_blocks, m.lo_cyl, m.hi_cyl), (1008, 2, 995));
    assert_eq!((m.rdb_blocks_lo, m.rdb_blocks_hi, m.num_parts), (0, 2015, 0));
}

#[test]
fn add_partition() {
    let mut m = model(996, 16, 63);
    assert_eq!(m.add_partition(b"DH0", 200, FFS), OK);
    assert_eq!((m.parts[0].low_cyl, m.parts[0].high_cyl), (2, 408));
    assert_eq!(name(&m.parts[0]), b"DH0");
    assert_eq!(m.add_partition(b"DH1", 200, FFS), OK);
    assert_eq!((m.parts[1].low_cyl, m.parts[1].high_cyl), (409, 815));
    assert_eq!(m.add_partition(b"DH0", 10, FFS), ERR_DUP_NAME);
    assert_eq!(m.add_partition(b"DH2", 500, FFS), ERR_NO_SPACE);
    assert_eq!(m.validate(), OK);
}

#[test]
fn serialize_parse() {
    let mut d = Ram::new();
    let mut m = model(996, 16, 63);
    m.add_partition(b"DH0", 200, FFS);
    m.add_partition(b"DH1", 200, FFS);
    assert_eq!(m.serialize(&mut d), OK);
    assert_eq!(g32(&d.0[0], 0), 0x5244534B);
    assert!(checksum_ok(&d.0[0], g32(&d.0[0], 4)));
    let mut r = Box::new(Model::zeroed());
    assert_eq!(r.parse(&mut d), OK);
    assert_eq!((r.cylinders, r.heads, r.sectors, r.num_parts), (996, 16, 63, 2));
    assert_eq!(name(&r.parts[0]), b"DH0");
    assert_eq!((r.parts[0].low_cyl, r.parts[0].high_cyl), (2, 408));
    assert_eq!(name(&r.parts[1]), b"DH1");
    assert_eq!((r.parts[1].low_cyl, r.parts[1].dos_type), (409, FFS));
}

#[test]
fn validate_negative() {
    let mut m = model(996, 16, 63);
    m.add_partition(b"DH0", 200, FFS);
    m.add_partition(b"DH1", 200, FFS);
    m.parts[1].low_cyl = m.parts[0].high_cyl;
    assert_eq!(m.validate(), ERR_OVERLAP);
    let mut m = model(996, 16, 63);
    m.add_partition(b"DH0", 200, FFS);
    m.parts[0].high_cyl = m.parts[0].low_cyl - 1;
    assert_eq!(m.validate(), ERR_RANGE);
    let mut m = model(996, 16, 63);
    m.add_partition(b"DH0", 200, FFS);
    m.parts[0].high_cyl = m.hi_cyl + 5;
    assert_eq!(m.validate(), ERR_NO_SPACE);
}

#[test]
fn add_at_and_set() {
    let mut m = model(996, 16, 63);
    assert_eq!(m.add_partition_at(b"DH0", 100, 50, FFS), 0);
    assert_eq!(m.parts[0].high_cyl, 100 + mb_to_cyls(50, 1008, 512) - 1);
    assert_eq!(m.set_partition(0, b"WORK", 30, FFS), OK);
    assert_eq!(name(&m.parts[0]), b"WORK");
    assert_eq!(m.parts[0].high_cyl, 100 + mb_to_cyls(30, 1008, 512) - 1);
    assert_eq!(m.set_partition(0, b"WORK", 100000, FFS), ERR_NO_SPACE);
    assert_eq!(m.validate(), OK);
    assert_eq!(m.add_partition_at(b"DH1", 100, 10, FFS), ERR_OVERLAP);
}

#[test]
fn add_cyl_and_rename() {
    let mut m = model(996, 16, 63);
    assert_eq!(m.add_partition_cyl(b"DH0", 2, 500, FFS), 0);
    assert_eq!(m.rename_partition(0, b"SYSTEM", FFS), OK);
    assert_eq!(name(&m.parts[0]), b"SYSTEM");
    assert_eq!((m.parts[0].low_cyl, m.parts[0].high_cyl), (2, 500));
    assert_eq!(m.add_partition_cyl(b"X", 400, 600, FFS), ERR_OVERLAP);
    assert_eq!(m.add_partition_cyl(b"Y", 900, 1000, FFS), ERR_NO_SPACE);
    assert_eq!(m.rename_partition(0, b"SYSTEM", FFS), OK);
    assert_eq!(m.validate(), OK);
}

#[test]
fn largest_free_gap() {
    let mut m = model(996, 16, 63);
    assert_eq!(m.largest_free_gap(), Some((2, 995)));
    m.add_partition(b"DH0", 100, FFS);
    assert_eq!(m.largest_free_gap(), Some((m.parts[0].high_cyl + 1, 995)));
    let mut m2 = model(996, 16, 63);
    assert_eq!(m2.add_partition_at(b"A", 2, 1, FFS), 0);
    assert_eq!(m2.add_partition_at(b"B", 990, 1, FFS), 1);
    assert_eq!(m2.largest_free_gap(), Some((m2.parts[0].high_cyl + 1, 989)));
    let low = m.parts[0].high_cyl + 1;
    assert_eq!(m.add_partition_cyl(b"DH1", low, 995, FFS), 1);
    assert_eq!(m.largest_free_gap(), None);
}

#[test]
fn largest_free_gap_terminates_on_wrapping_bounds() {
    // C spins forever here because high_cyl + 1 wraps to 0.
    let mut m = model(996, 16, 63);
    m.hi_cyl = u32::MAX;
    m.add_partition_cyl(b"DH0", 2, u32::MAX, FFS);
    let _ = m.largest_free_gap();
}

#[test]
fn part_flags() {
    let mut d = Ram::new();
    let mut m = model(996, 16, 63);
    m.add_partition(b"DH0", 200, FFS);
    let p = &mut m.parts[0];
    assert_eq!((p.maxtransfer, p.mask, p.bootable, p.boot_pri), (0x7FFF_FFFF, 0x7FFF_FFFE, false, 0));
    (p.maxtransfer, p.mask, p.bootable, p.boot_pri) = (0x1FE00, 0xFFFF_FFFE, true, 5);
    assert_eq!(m.serialize(&mut d), OK);
    let mut r = Box::new(Model::zeroed());
    assert_eq!(r.parse(&mut d), OK);
    let p = &r.parts[0];
    assert_eq!((p.maxtransfer, p.mask, p.bootable, p.boot_pri), (0x1FE00, 0xFFFF_FFFE, true, 5));
}

#[test]
fn split_equal() {
    let mut m = model(996, 16, 63);
    assert_eq!(m.split_equal(4, FFS), OK);
    assert_eq!((m.num_parts, m.parts[0].low_cyl, m.parts[3].high_cyl), (4, 2, 995));
    for i in 1..4 { assert_eq!(m.parts[i].low_cyl, m.parts[i - 1].high_cyl + 1); }
    assert_eq!(name(&m.parts[0]), b"DH0");
    assert_eq!(name(&m.parts[3]), b"DH3");
    assert_eq!(m.validate(), OK);
    assert_eq!(m.split_equal(1, FFS), OK);
    assert_eq!((m.num_parts, m.parts[0].low_cyl, m.parts[0].high_cyl), (1, 2, 995));
    assert_ne!(m.split_equal(0, FFS), OK);
    assert_ne!(m.split_equal(MAX_PARTS as i32 + 1, FFS), OK);
    assert_ne!(model(5, 1, 1).split_equal(4, FFS), OK);
}

#[test]
fn split_range() {
    let mut m = model(996, 16, 63);
    assert!(m.add_partition_cyl(b"DH0", 2, 51, FFS) >= 0);
    assert_eq!(m.split_range(52, 995, 3, FFS), OK);
    assert_eq!(m.num_parts, 4);
    assert_eq!(name(&m.parts[1]), b"DH1");
    assert_eq!(name(&m.parts[3]), b"DH3");
    assert_eq!((m.parts[1].low_cyl, m.parts[3].high_cyl), (52, 995));
    for i in 2..4 { assert_eq!(m.parts[i].low_cyl, m.parts[i - 1].high_cyl + 1); }
    assert_eq!(m.validate(), OK);
    assert_ne!(m.split_range(52, 995, 0, FFS), OK);
    assert_ne!(model(996, 16, 63).split_range(2, 4, 4, FFS), OK);
}

#[test]
fn short_table_size() {
    let mut d = Ram::new();
    let mut m = model(996, 16, 63);
    m.add_partition(b"DH0", 200, FFS);
    assert_eq!(m.serialize(&mut d), OK);
    let b = &mut d.0[1];
    p32(b, 128, 11);
    for i in 13..=16 { p32(b, 128 + i * 4, 0xDEADBEEF); }
    set_checksum(b, 64, 8);
    let mut r = Box::new(Model::zeroed());
    assert_eq!(r.parse(&mut d), OK);
    let p = &r.parts[0];
    assert_eq!((p.dos_type, p.maxtransfer, p.mask, p.boot_pri), (FFS, 0x7FFF_FFFF, 0x7FFF_FFFE, 0));
}

#[test]
fn resize_cyl() {
    let mut m = model(996, 16, 63);
    m.add_partition_cyl(b"DH0", 2, 51, FFS);
    m.add_partition_cyl(b"DH1", 100, 199, FFS);
    m.add_partition_cyl(b"DH2", 300, 399, FFS);
    for (l, h) in [(100, 250), (60, 250), (60, 120), (110, 120)] {
        assert_eq!(m.resize_cyl(1, l, h), OK);
        assert_eq!((m.parts[1].low_cyl, m.parts[1].high_cyl), (l, h));
    }
    assert_eq!(m.resize_cyl(1, 110, 300), ERR_OVERLAP);
    assert_eq!((m.parts[1].low_cyl, m.parts[1].high_cyl), (110, 120));
    assert_eq!(m.resize_cyl(2, 300, 996), ERR_NO_SPACE);
    assert_eq!((m.parts[2].low_cyl, m.parts[2].high_cyl), (300, 399));
    assert_eq!(m.resize_cyl(1, 200, 199), ERR_RANGE);
    assert_eq!(m.resize_cyl(99, 100, 200), ERR_RANGE);
    assert_eq!(m.resize_cyl(1, 150, 150), OK);
}

#[test]
fn gap_helpers() {
    let mut m = model(996, 16, 63);
    m.add_partition_cyl(b"DH0", 2, 51, FFS);
    m.add_partition_cyl(b"DH1", 100, 199, FFS);
    m.add_partition_cyl(b"DH2", 300, 399, FFS);
    assert_eq!((m.gap_end_after(1), m.gap_start_before(1)), (300, 52));
    assert_eq!((m.gap_start_before(0), m.gap_end_after(2)), (2, 996));
    assert_eq!((m.gap_end_after(0), m.gap_start_before(2)), (100, 200));
    assert_eq!(m.gap_end_after(99), 996);
}

#[test]
fn delete_partition() {
    let mut m = model(996, 16, 63);
    m.add_partition(b"A", 10, FFS);
    m.add_partition(b"B", 10, FFS);
    m.add_partition(b"C", 10, FFS);
    assert_eq!(m.delete_partition(1), OK);
    assert_eq!((m.num_parts, name(&m.parts[1])), (2, &b"C"[..]));
    assert_eq!(m.delete_partition(2), ERR_RANGE);
}

// ---- embedded filesystems ----

#[test]
fn lseg_block_count_table() {
    for (n, c) in [(0, 0), (1, 1), (492, 1), (493, 2), (984, 2), (985, 3)] {
        assert_eq!(lseg_block_count(n), c);
    }
}

#[test]
fn serialize_with_fs_forces_seglist_patch_flag() {
    let mut d = Ram::new();
    let mut m = model(100, 16, 63);
    m.add_partition(b"DH0", 20, FFS);
    with_fs(&mut m, 0x50465303, 1000);
    m.fs[0].version = (53 << 16) | 3;
    assert_eq!(m.serialize(&mut d), OK);
    let f = g32(&d.0[0], 32) as usize;
    assert_eq!(&d.0[f][..4], b"FSHD");
    assert_ne!(g32(&d.0[f], 40) & 0x80, 0);
}

#[test]
fn capacity_guard() {
    let mut d = Ram::new();
    let mut m = model(50, 4, 4);
    with_fs(&mut m, 0x50465303, 200000);
    assert_eq!(m.serialize(&mut d), ERR_NO_RDB_SPACE);
    assert!(d.0.iter().all(|b| b.iter().all(|&x| x == 0)), "must write nothing");
}

#[test]
fn fs_roundtrip_and_last_block_summedlongs() {
    let mut d = Ram::new();
    let mut m = model(100, 16, 63);
    m.add_partition(b"DH0", 20, FFS);
    with_fs(&mut m, 0x50465303, 1000);
    m.fs[0].version = (53 << 16) | 3;
    assert_eq!(m.serialize(&mut d), OK);
    let (mut b, mut full, mut last, mut total) = (g32(&d.0[g32(&d.0[0], 32) as usize], 72), 0, 0, 0);
    while b != NULL_BLOCK {
        last = g32(&d.0[b as usize], 4);
        if last == 128 { full += 1; }
        total += (last - 5) * 4;
        b = g32(&d.0[b as usize], 16);
    }
    assert_eq!((full, last, total), (2, 9, 1000));
    let mut r = Box::new(Model::zeroed());
    assert_eq!(r.parse(&mut d), OK);
    assert_eq!((r.num_fs, r.fs[0].dos_type, r.fs[0].version), (1, 0x50465303, (53 << 16) | 3));
    assert_eq!(r.fs[0].seg(), unsafe { core::slice::from_raw_parts(fake_seg(1000), 1000) });
    // Re-save: bytes identical.
    let mut d2 = Ram::new();
    assert_eq!(r.serialize(&mut d2), OK);
    assert!(d.0 == d2.0);
}

#[test]
fn rdb_present_classifies() {
    let mut d = Ram::new();
    assert_eq!(present(&mut d), ERR_NO_RDB);
    assert_eq!(model(100, 16, 63).serialize(&mut d), OK);
    assert_eq!(present(&mut d), OK);
}

#[test]
fn lseg_bad_checksum_rejected() {
    let mut d = Ram::new();
    let mut m = model(100, 16, 63);
    m.add_partition(b"DH0", 20, FFS);
    with_fs(&mut m, 0x50465303, 600);
    assert_eq!(m.serialize(&mut d), OK);
    let l = g32(&d.0[g32(&d.0[0], 32) as usize], 72) as usize;
    d.0[l][20] ^= 0xFF;
    let mut r = Box::new(Model::zeroed());
    r.parse(&mut d);
    assert_eq!(r.num_fs, 0);
}

#[test]
fn nomount_roundtrip() {
    let mut d = Ram::new();
    let mut m = model(100, 16, 63);
    m.add_partition(b"DH0", 20, FFS);
    m.parts[0].flags = PBFF_NOMOUNT;
    m.add_partition(b"DH1", 20, FFS);
    (m.parts[1].flags, m.parts[1].bootable) = (PBFF_BOOTABLE, true);
    assert_eq!(m.serialize(&mut d), OK);
    let mut r = Box::new(Model::zeroed());
    assert_eq!(r.parse(&mut d), OK);
    assert!(r.parts[0].flags & PBFF_NOMOUNT != 0 && !r.parts[0].bootable);
    assert!(r.parts[1].bootable && r.parts[1].flags & PBFF_NOMOUNT == 0);
    r.parts[1].bootable = false;
    let mut d2 = Ram::new();
    assert_eq!(r.serialize(&mut d2), OK);
    let mut r2 = Box::new(Model::zeroed());
    assert_eq!(r2.parse(&mut d2), OK);
    assert!(r2.parts[0].flags & PBFF_NOMOUNT != 0);
    assert!(!r2.parts[1].bootable && r2.parts[1].flags & PBFF_BOOTABLE == 0);
}

#[test]
fn adaptive_reserve() {
    let m = model(1000, 16, 63);
    assert_eq!((m.cyl_blocks, m.lo_cyl, m.rdb_blocks_hi), (1008, 2, 2015));
    let mut m = model(9600, 1, 32);
    assert_eq!((m.cyl_blocks, m.lo_cyl), (32, 32));
    assert!(m.rdb_blocks_hi + 1 >= 1024);
    assert!(m.add_partition(b"DH0", 1, FFS) >= 0);
    with_fs(&mut m, 0x50465303, 58000);
    assert_eq!(m.serialize(&mut Ram::new()), OK);
    let m = model(50, 4, 4);
    assert!(m.lo_cyl <= 12 && m.lo_cyl < m.hi_cyl);
}

// ---- golden blocks from the pinned C implementation ----

fn gold_header(chk: u32, fshd: u32, high: u32) -> Block {
    let mut b = Block::ZERO;
    for (o, v) in [(0, 0x5244534B), (4, 64), (8, chk), (12, 7), (16, 512), (24, NULL_BLOCK), (28, 1),
        (32, fshd), (36, NULL_BLOCK), (64, 64), (68, 32), (72, 4), (76, 1), (80, 64), (96, 64),
        (100, 64), (104, 3), (132, 1023), (136, 8), (140, 63), (144, 128), (152, high)] { p32(&mut b, o, v); }
    b
}
fn gold_part(last: u8, chk: u32, next: u32, low: u32, high: u32) -> Block {
    let mut b = Block::ZERO;
    for (o, v) in [(0, 0x50415254), (4, 64), (8, chk), (12, 7), (16, next), (128, 16), (132, 128),
        (140, 4), (144, 1), (148, 32), (152, 2), (164, low), (168, high), (172, 30),
        (180, 0x7FFF_FFFF), (184, 0x7FFF_FFFE), (192, FFS)] { p32(&mut b, o, v); }
    b[36..40].copy_from_slice(&[3, 68, 72, last]);
    b
}
const HUNK: [u8; 40] = [0, 0, 3, 0xF3, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
    0, 0, 3, 0xE9, 0, 0, 0, 1, 0x4E, 0x75, 0, 0, 0, 0, 3, 0xF2];
fn gold_fshd(chk: u32, seg: u32) -> Block {
    let mut b = Block::ZERO;
    for (o, v) in [(0, 0x46534844), (4, 64), (8, chk), (12, 7), (16, NULL_BLOCK), (32, FFS),
        (36, 0x10000), (40, 0x80), (60, 4096), (64, 10), (72, seg), (76, NULL_BLOCK)] { p32(&mut b, o, v); }
    b
}
fn gold_lseg() -> Block {
    let mut b = Block::ZERO;
    for (o, v) in [(0, 0x4C534547), (4, 15), (8, 0x6537AED3), (12, 7), (16, NULL_BLOCK)] { p32(&mut b, o, v); }
    b[20..60].copy_from_slice(&HUNK);
    b
}
fn gold_model() -> Box<Model> {
    let mut m = model(64, 4, 32);
    assert_eq!(m.add_partition(b"DH0", 1, FFS), OK);
    assert_eq!(m.add_partition(b"DH1", 1, FFS), OK);
    m
}

#[test]
fn dos_envec_matches_partition_geometry() {
    let m = gold_model();
    assert_eq!(m.dos_envec(1), Some([
        16, 128, 0, 4, 1, 32, 2, 0, 0, 24, 39, 30, 0,
        DEFAULT_MAXTRANSFER, DEFAULT_MASK, 0, FFS,
    ]));
    assert_eq!(m.dos_envec(2), None);
}


#[test]
fn golden_rdsk_and_part() {
    let mut d = Ram::new();
    assert_eq!(gold_model().serialize(&mut d), OK);
    assert!(d.0[0] == gold_header(0xADBBA480, NULL_BLOCK, 2));
    assert!(d.0[1] == gold_part(48, 0x682B113F, 2, 8, 23));
    assert!(d.0[2] == gold_part(49, 0x682B1121, NULL_BLOCK, 24, 39));
}

#[test]
fn golden_with_filesystem() {
    let mut d = Ram::new();
    let mut m = gold_model();
    m.num_fs = 1;
    let f = &mut m.fs[0];
    (f.dos_type, f.version, f.dn_stack, f.dn_pri, f.dn_globalvec) = (FFS, 0x10000, 4096, 10, NULL_BLOCK);
    let img = Box::leak(Box::new(HUNK));
    unsafe { f.set_seg(img.as_mut_ptr(), 40) };
    assert_eq!(m.serialize(&mut d), OK);
    assert!(d.0[0] == gold_header(0xADBBA47A, 3, 4));
    assert!(d.0[3] == gold_fshd(0x755C53E6, 4));
    assert!(d.0[4] == gold_lseg());
    let mut r = Box::new(Model::zeroed());
    assert_eq!(r.parse(&mut d), OK);
    assert_eq!((r.num_parts, r.num_fs, r.fs[0].dos_type), (2, 1, FFS));
    assert_eq!(r.fs[0].seg(), &HUNK);
}

// ---- intentional difference: BadBlockList / DriveInit survive Save ----

fn chain_block(d: &mut Ram, at: usize, id: u32, next: u32) {
    let b = &mut d.0[at];
    p32(b, 0, id);
    p32(b, 4, 64);
    p32(b, 16, next);
    set_checksum(b, 64, 8);
}
const BADB: u32 = 0x42414442;
const LSEG: u32 = 0x4C534547;

fn disk_with_chains(bad: u32, init: u32) -> Ram {
    let mut d = Ram::new();
    assert_eq!(gold_model().serialize(&mut d), OK);
    p32(&mut d.0[0], 24, bad);
    p32(&mut d.0[0], 36, init);
    set_checksum(&mut d.0[0], 64, 8);
    d
}

#[test]
fn retains_badblock_and_driveinit_through_save() {
    let mut d = disk_with_chains(100, 200);
    chain_block(&mut d, 100, BADB, 101);
    chain_block(&mut d, 101, BADB, NULL_BLOCK);
    chain_block(&mut d, 200, LSEG, NULL_BLOCK);
    let before = (d.0[100], d.0[101], d.0[200]);
    let mut r = Box::new(Model::zeroed());
    assert_eq!(r.parse(&mut d), OK);
    assert_eq!((r.bad_block_list, r.drive_init), (100, 200));
    assert_eq!(r.serialize(&mut d), OK);
    assert_eq!((g32(&d.0[0], 24), g32(&d.0[0], 36)), (100, 200));
    assert!(checksum_ok(&d.0[0], 64));
    assert!((d.0[100], d.0[101], d.0[200]) == before);
}

#[test]
fn refuses_save_that_would_overwrite_retained_chain() {
    // Block 2 is both a retained BADB block and the slot for PART #2.
    let mut d = disk_with_chains(100, NULL_BLOCK);
    chain_block(&mut d, 100, BADB, 2);
    let mut r = Box::new(Model::zeroed());
    assert_eq!(r.parse(&mut d), OK);
    chain_block(&mut d, 2, BADB, NULL_BLOCK);
    let snapshot = d.0.clone();
    assert_eq!(r.serialize(&mut d), ERR_CHAIN);
    assert!(d.0 == snapshot, "refused save must write nothing");
}

#[test]
fn refuses_save_when_retained_chain_is_unverifiable() {
    let mut d = disk_with_chains(100, NULL_BLOCK); // block 100 is not a BADB block
    let mut r = Box::new(Model::zeroed());
    assert_eq!(r.parse(&mut d), OK);
    let snapshot = d.0.clone();
    assert_eq!(r.serialize(&mut d), ERR_CHAIN);
    assert!(d.0 == snapshot);
    // Clearing the pointer is the explicit way out.
    r.bad_block_list = NULL_BLOCK;
    assert_eq!(r.serialize(&mut d), OK);
}

#[test]
fn refuses_cyclic_retained_chain() {
    let mut d = disk_with_chains(100, NULL_BLOCK);
    chain_block(&mut d, 100, BADB, 101);
    chain_block(&mut d, 101, BADB, 100);
    let mut r = Box::new(Model::zeroed());
    assert_eq!(r.parse(&mut d), OK);
    assert_eq!(r.serialize(&mut d), ERR_CHAIN);
}

// ---- Save preserves what HDPart does not edit ----

fn parsed(d: &mut Ram) -> Box<Model> {
    let mut r = Box::new(Model::zeroed());
    assert_eq!(r.parse(d), OK);
    r
}

/// Fields a naive rebuild would drop, with checksums repaired.
fn disk_with_foreign_fields() -> Ram {
    let mut d = Ram::new();
    let mut m = gold_model();
    m.num_fs = 1;
    m.fs[0].dos_type = FFS;
    let img = Box::leak(Box::new(HUNK));
    unsafe { m.fs[0].set_seg(img.as_mut_ptr(), 40) };
    assert_eq!(m.serialize(&mut d), OK);
    p32(&mut d.0[0], 12, 3); // HostID
    p32(&mut d.0[0], 20, 0x12); // Flags
    p32(&mut d.0[0], 76, 9); // Interleave
    p32(&mut d.0[0], 148, 7); // AutoParkSeconds
    d.0[0][160..168].copy_from_slice(b"VENDOR  ");
    set_checksum(&mut d.0[0], 64, 8);
    for b in [1, 2] {
        p32(&mut d.0[b], 32, 0x55); // DevFlags
        p32(&mut d.0[b], 128 + 7 * 4, 11); // PreAlloc
        p32(&mut d.0[b], 128 + 12 * 4, 1); // BufMemType
        p32(&mut d.0[b], 240, 0xCAFE); // past the DosEnvec
        set_checksum(&mut d.0[b], 64, 8);
    }
    p32(&mut d.0[3], 20, 0x77); // FSHD Flags
    p32(&mut d.0[3], 88, 0xBEEF); // FSHD reserved
    set_checksum(&mut d.0[3], 64, 8);
    d
}

#[test]
fn save_is_byte_identical_when_nothing_was_edited() {
    let mut d = disk_with_foreign_fields();
    let before = d.0.clone();
    let r = parsed(&mut d);
    assert_eq!(r.serialize(&mut d), OK);
    for (i, (a, b)) in before.iter().zip(d.0.iter()).enumerate() {
        assert!(a == b, "block {i} changed");
    }
}

#[test]
fn edit_changes_only_the_edited_fields() {
    let mut d = disk_with_foreign_fields();
    let mut r = parsed(&mut d);
    assert_eq!(r.rename_partition(0, b"WORK", FFS), OK);
    assert_eq!(r.serialize(&mut d), OK);
    let p = &d.0[1];
    assert_eq!(&p[36..41], b"\x04WORK");
    assert_eq!((g32(p, 32), g32(p, 128 + 7 * 4), g32(p, 128 + 12 * 4), g32(p, 240)), (0x55, 11, 1, 0xCAFE));
    assert!(checksum_ok(p, 64));
    assert_eq!(&d.0[0][160..168], b"VENDOR  ");
    assert_eq!((g32(&d.0[0], 12), g32(&d.0[0], 20), g32(&d.0[0], 76), g32(&d.0[0], 148)), (3, 0x12, 9, 7));
}

#[test]
fn deleting_a_partition_keeps_the_survivors_fields() {
    let mut d = disk_with_foreign_fields();
    let mut r = parsed(&mut d);
    assert_eq!(r.delete_partition(0), OK);
    assert_eq!(r.serialize(&mut d), OK);
    assert_eq!(&d.0[1][36..40], b"\x03DH1");
    assert_eq!((g32(&d.0[1], 32), g32(&d.0[1], 16)), (0x55, NULL_BLOCK));
    assert_eq!(&d.0[2][..4], b"FSHD");
    assert_eq!(g32(&d.0[2], 88), 0xBEEF);
}

#[test]
fn short_table_keeps_slots_unless_an_edit_needs_them() {
    let mut d = disk_with_foreign_fields();
    p32(&mut d.0[1], 128, 11);
    for i in 12..=16 { p32(&mut d.0[1], 128 + i * 4, 0xDEADBEEF); }
    set_checksum(&mut d.0[1], 64, 8);
    let before = d.0[1];
    let mut r = parsed(&mut d);
    assert_eq!(r.serialize(&mut d), OK);
    assert!(d.0[1] == before, "unedited short table must not change");
    r.parts[0].dos_type = 0x50465303;
    assert_eq!(r.serialize(&mut d), OK);
    let p = &d.0[1];
    assert_eq!((g32(p, 128), g32(p, 128 + 12 * 4), g32(p, 128 + 16 * 4)), (16, 0, 0x50465303));
    assert_eq!((g32(p, 128 + 13 * 4), g32(p, 128 + 14 * 4)), (DEFAULT_MAXTRANSFER, DEFAULT_MASK));
}

#[test]
fn rdsk_above_block_zero_stays_put() {
    let mut src = Ram::new();
    assert_eq!(gold_model().serialize(&mut src), OK);
    let mut d = Ram::new();
    d.0[0][..4].copy_from_slice(b"BOOT");
    d.0[1][..4].copy_from_slice(b"KEEP");
    d.0[3] = src.0[0];
    p32(&mut d.0[3], 28, 4);
    p32(&mut d.0[3], 152, 5); // HighRDSKBlock
    set_checksum(&mut d.0[3], 64, 8);
    d.0[4] = src.0[1];
    p32(&mut d.0[4], 16, 5);
    set_checksum(&mut d.0[4], 64, 8);
    d.0[5] = src.0[2];
    let before = d.0.clone();
    let r = parsed(&mut d);
    assert_eq!((r.rdsk_block, r.num_parts), (3, 2));
    assert_eq!(r.serialize(&mut d), OK);
    assert!(d.0 == before, "RDSK at block 3 must round-trip in place");
}

#[test]
fn refuses_save_after_rejected_filesystem() {
    let mut d = disk_with_foreign_fields();
    d.0[4][20] ^= 0xFF; // corrupt the LSEG
    let r = parsed(&mut d);
    assert_eq!((r.num_fs, r.incomplete), (0, true));
    let snapshot = d.0.clone();
    assert_eq!(r.serialize(&mut d), ERR_INCOMPLETE);
    assert!(d.0 == snapshot);
}

#[test]
fn refuses_save_after_broken_partition_chain() {
    let mut d = disk_with_foreign_fields();
    d.0[2][40] ^= 0xFF; // second PART now fails its checksum
    let r = parsed(&mut d);
    assert_eq!((r.num_parts, r.incomplete), (1, true));
    let snapshot = d.0.clone();
    assert_eq!(r.serialize(&mut d), ERR_INCOMPLETE);
    assert!(d.0 == snapshot);
}

#[test]
fn clean_parse_is_not_incomplete() {
    let mut d = disk_with_foreign_fields();
    assert!(!parsed(&mut d).incomplete);
}
