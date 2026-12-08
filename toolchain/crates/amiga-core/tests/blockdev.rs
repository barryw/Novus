use amiga_core::blockdev::*;

#[test]
fn device_names() {
    assert!(is_device_name(b"scsi.device"));
    assert!(is_device_name(b"X.DEVICE"));
    assert!(!is_device_name(b".device"));
    assert!(!is_device_name(b"ram-handler"));
    assert!(!is_device_name(b"bad\x01.device"));
    assert!(!is_device_name(&[b'a'; 61]));
}

#[test]
fn sizes_and_partitionable() {
    assert_eq!(blocks_to_mb(2048, 512), 1);
    assert_eq!(blocks_to_mb(2047, 512), 0);
    assert_eq!(blocks_to_mb(10, 0), 0);
    assert!(is_partitionable(b"scsi.device", 1));
    assert!(!is_partitionable(b"scsi.device", 0));
    assert!(!is_partitionable(b"trackdisk.device", 1760));
}

#[test]
fn read_capacity() {
    assert_eq!(parse_read_capacity10(&[0, 0, 0x0F, 0xFF, 0, 0, 2, 0]), Some((512, 4096)));
    assert_eq!(parse_read_capacity10(&[0, 0, 0, 9, 0, 0, 0, 0]), Some((512, 10)));
    assert_eq!(parse_read_capacity10(&[255, 255, 255, 255, 0, 0, 2, 0]), None);
}

#[test]
fn synthesized_chs() {
    assert_eq!(synth_chs(0), (0, 0, 0));
    assert_eq!(synth_chs(1007), (1007, 1, 1));
    assert_eq!(synth_chs(2016), (2, 16, 63));
}

#[test]
fn unique_list() {
    let mut list = [DiskEntry::EMPTY; 2];
    let mut n = 0;
    assert_eq!(add_unique(&mut list, &mut n, b"a.device\0", 0), Some(0));
    assert_eq!(add_unique(&mut list, &mut n, b"a.device", 0), Some(0));
    assert_eq!(add_unique(&mut list, &mut n, b"a.device", 1), Some(1));
    assert_eq!(add_unique(&mut list, &mut n, b"b.device", 0), None);
    assert_eq!((n, find(&list[..n], b"a.device", 1)), (2, Some(1)));
}

#[test]
fn liveness_fails_safe() {
    assert_eq!(decide_liveness(true, true, true), Liveness::Boot);
    assert_eq!(decide_liveness(false, true, true), Liveness::Mounted);
    assert_eq!(decide_liveness(false, false, false), Liveness::Unknown);
    assert_eq!(decide_liveness(false, false, true), Liveness::Clear);
}
