
# Finding a disk

[`discover_driver`] probes units of one named exec device. [`discover`]
probes all candidate drivers and units, which can spin or click drives.
Discovery and [`classify`] are separate: a disk's presence or RDB status does
not say whether writing it is safe. `Liveness::Boot`, `Mounted`, or `Unknown`
must stop any write path. `Clear` only means this process did not find a boot
or mounted partition; still verify driver, unit, identity, and backup before
editing media. `DiskEntry::driver` is a NUL-terminated byte array; pass
[`c_bytes`] when a slice without the terminator is needed.

## Example: inspect one driver's disks without writing

```rust,no_run
#[cfg(target_arch = "m68k")]
fn main() {
    use amiga_core::blockdev::{c_bytes, classify, discover_driver, DiskEntry, MAX_DISKS};
    use amiga_core::Dos;
    let Some(dos) = Dos::startup() else { return; };
    let mut disks = [DiskEntry::EMPTY; MAX_DISKS];
    let count = discover_driver(&dos, c"scsi.device", &mut disks);
    for disk in &disks[..count] {
        let liveness = classify(&dos, c_bytes(&disk.driver), disk.unit);
        println!("unit {}: {:?}, {:?}", disk.unit, disk.status, liveness);
    }
}
#[cfg(not(target_arch = "m68k"))]
fn main() {}
```

Open a selected disk with [`BlockDevice::open`]. It implements
`amiga_core::rdb::Disk`, so it can be moved into `amiga_core::rdb::RdbSession::read` for
read-only inspection. Block I/O supports 512-byte sectors; inspect
[`Geometry`] before assuming capacity or cylinder layout. `RdbSession::save`
can leave a partial update after an I/O failure.

## Inspect one selected unit

Probe a known driver and unit when possible; this avoids spinning every
candidate device. `geometry()` may synthesize CHS values after SCSI READ
CAPACITY, so treat those as display guidance, not a disk manufacturer's
partitioning recommendation. It also establishes the logical block size for
subsequent I/O. RDB block reads require exactly 512-byte sectors.

```rust,no_run
#[cfg(target_arch = "m68k")]
fn inspect() -> Result<(), &'static str> {
    use amiga_core::blockdev::BlockDevice;
    use amiga_core::rdb::RdbSession;
    let mut disk = BlockDevice::open(c"scsi.device", 0).ok_or("cannot open disk")?;
    let geometry = disk.geometry();
    if !geometry.has_media || geometry.block_bytes != 512 {
        return Err("no supported media");
    }
    let session = RdbSession::read(disk).map_err(|_| "no readable RDB")?;
    for part in session.model().parts() {
        println!("{}..={} type {:08X}", part.low_cyl, part.high_cyl, part.dos_type);
    }
    Ok(())
}
```

`media_present()` returns false only when the driver positively reports no
media; an unsupported change-state command does not prove media is present.
`inquiry_model()` returns false if SCSI passthrough is unavailable. Neither
result alone authorizes a write. Keep the [`Liveness`] result and checked disk
identity near the code that calls `RdbSession::save`.
