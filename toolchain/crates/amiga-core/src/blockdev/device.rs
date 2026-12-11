use super::{parse_read_capacity10, synth_chs};
use crate::{IoDevice, sized_alloc, sized_free};
use crate::rdb::{Block, Disk};
use amiga_sys::types as t;
use core::ffi::{CStr, c_void};
use core::mem::{size_of, zeroed};
use core::ptr::null_mut;

#[derive(Clone, Copy, Default)]
/// Capacity and CHS values reported or inferred for an open disk unit.
pub struct Geometry {
    /// Bytes per logical block; block I/O currently requires 512.
    pub block_bytes: u32,
    /// Cylinder count, possibly synthesized from READ CAPACITY.
    pub cylinders: u32,
    /// Heads per cylinder.
    pub heads: u32,
    /// Sectors per track.
    pub sectors: u32,
    /// Total logical blocks.
    pub total_blocks: u32,
    /// Whether the device reported usable media.
    pub has_media: bool,
}

#[repr(align(4))]
struct Aligned<const N: usize>([u8; N]);

/// An open disk unit. Block I/O is limited to 512-byte sectors.
pub struct BlockDevice {
    io: IoDevice,
    block_bytes: u32,
}

impl BlockDevice {
    /// Opens an exec device and unit for synchronous 512-byte block I/O.
    ///
    /// Returns `None` if the driver or unit cannot be opened.
    pub fn open(driver: &CStr, unit: u32) -> Option<Self> {
        Some(Self { io: IoDevice::open(driver, unit)?, block_bytes: 512 })
    }

    /// Asks TD_GETGEOMETRY, falling back to SCSI READ CAPACITY for controllers
    /// that do not implement it or report zero blocks.
    pub fn geometry(&mut self) -> Geometry {
        // SAFETY: DriveGeometry is plain data, and DoIO fills at most its length.
        let (dg, err) = unsafe {
            let mut dg: t::DriveGeometry = zeroed();
            let p = (&raw mut dg).cast::<c_void>();
            let (err, _) = self.io.do_io(t::TD_GETGEOMETRY, p, size_of::<t::DriveGeometry>() as u32, 0);
            (dg, err)
        };
        let mut g = Geometry {
            block_bytes: if dg.dg_SectorSize != 0 { dg.dg_SectorSize } else { 512 },
            cylinders: dg.dg_Cylinders,
            heads: dg.dg_Heads,
            sectors: dg.dg_TrackSectors,
            total_blocks: dg.dg_TotalSectors,
            has_media: err == 0,
        };
        if (err != 0 || g.total_blocks == 0)
            && let Some((size, total)) = self.read_capacity()
            && total > 0
        {
            (g.cylinders, g.heads, g.sectors) = synth_chs(total);
            g.block_bytes = size;
            g.total_blocks = total;
            g.has_media = true;
        }
        self.block_bytes = g.block_bytes;
        g
    }

    /// False only when the driver positively reports no disk.
    pub fn media_present(&mut self) -> bool {
        // SAFETY: TD_CHANGESTATE transfers no data.
        let (err, actual) = unsafe { self.io.do_io(t::TD_CHANGESTATE, null_mut(), 0, 0) };
        err != 0 || actual == 0
    }

    fn scsi_read(&mut self, cdb: &mut [u8], data: *mut u8, length: u32) -> bool {
        let mut sense = Aligned([0u8; 32]);
        // SAFETY: SCSICmd is plain data, and every pointer outlives the DoIO.
        unsafe {
            let mut sc: t::SCSICmd = zeroed();
            sc.scsi_Data = data.cast();
            sc.scsi_Length = length;
            sc.scsi_Command = cdb.as_mut_ptr();
            sc.scsi_CmdLength = cdb.len() as u16;
            sc.scsi_Flags = (t::SCSIF_READ | t::SCSIF_AUTOSENSE) as u8;
            sc.scsi_SenseData = sense.0.as_mut_ptr();
            sc.scsi_SenseLength = 32;
            let p = (&raw mut sc).cast::<c_void>();
            self.io.do_io(t::HD_SCSICMD, p, size_of::<t::SCSICmd>() as u32, 0).0 == 0
        }
    }

    fn read_capacity(&mut self) -> Option<(u32, u32)> {
        let mut cdb = [0u8; 10];
        cdb[0] = 0x25;
        let mut data = Aligned([0u8; 8]);
        if !self.scsi_read(&mut cdb, data.0.as_mut_ptr(), 8) {
            return None;
        }
        parse_read_capacity10(&data.0)
    }

    /// Fills `model` with "VENDOR PRODUCT" from INQUIRY, NUL-terminated.
    /// Returns false if the device has no SCSI passthrough.
    pub fn inquiry_model(&mut self, model: &mut [u8; 40]) -> bool {
        model[0] = 0;
        let mut cdb = [0x12, 0, 0, 0, 36, 0];
        let mut data = Aligned([0u8; 36]);
        if !self.scsi_read(&mut cdb, data.0.as_mut_ptr(), 36) {
            return false;
        }
        let mut n = 0;
        for field in [&data.0[8..16], &data.0[16..32]] {
            if n > 0 && n < 39 {
                model[n] = b' ';
                n += 1;
            }
            for &c in field {
                if (32..127).contains(&c) && n < 39 {
                    model[n] = c;
                    n += 1;
                }
            }
            while n > 0 && model[n - 1] == b' ' {
                n -= 1;
            }
        }
        model[n] = 0;
        true
    }

    fn transfer(&mut self, command: u32, block: u32, buf: *mut c_void) -> bool {
        if self.block_bytes != 512 {
            return true;
        }
        // Refuse rather than wrap the 32-bit byte offset onto the start of the disk.
        let Some(offset) = block.checked_mul(512) else { return true };
        // SAFETY: callers pass a 512-byte block buffer.
        unsafe { self.io.do_io(command, buf, 512, offset).0 != 0 }
    }
}

impl Disk for BlockDevice {
    fn read(&mut self, block: u32, buf: &mut Block) -> bool {
        self.transfer(t::CMD_READ, block, (buf as *mut Block).cast())
    }
    fn write(&mut self, block: u32, buf: &Block) -> bool {
        // The device only reads this buffer for CMD_WRITE.
        self.transfer(t::CMD_WRITE, block, (buf as *const Block).cast_mut().cast())
    }
    fn seg_alloc(&mut self, n: u32) -> *mut u8 {
        // SAFETY: the trait's caller frees what it keeps with seg_free.
        unsafe { sized_alloc(n) }
    }
    unsafe fn seg_free(&mut self, p: *mut u8) {
        // SAFETY: forwarded from the trait's contract.
        unsafe { sized_free(p) }
    }
}
