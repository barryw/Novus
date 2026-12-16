//! Owned Miggy1200 SANA-II control requests. Packet transfer callbacks are not
//! needed for this driver's queries, statistics, or event cancellation.

use crate::{Dos, IoDevice};
use amiga_sys::{exec, exec_base, types as t};
use core::ffi::{CStr, c_void};
use core::mem::{size_of, zeroed};
use core::ptr::null_mut;

/// SANA-II command failure and wire-specific error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
    /// SANA-II `io_Error`.
    pub io: i8,
    /// Wire-specific `ios2_WireError`.
    pub wire: u32,
}

/// Ethernet device capabilities and station address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceQuery {
    /// Maximum payload bytes.
    pub mtu: u32,
    /// Station address width in bits.
    pub address_bits: u16,
    /// SANA-II wire type.
    pub hardware_type: u32,
    /// Station Ethernet address.
    pub mac: [u8; 6],
}

/// SANA-II global packet counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlobalStats {
    /// Received packets.
    pub received: u32,
    /// Sent packets.
    pub sent: u32,
    /// Received packets without a tracked type.
    pub unknown_types: u32,
    /// Hardware receive overruns.
    pub overruns: u32,
    /// Invalid received packets.
    pub bad_data: u32,
}

/// Outcome of guarded Miggy1200 SANA-II resident removal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnloadStatus {
    /// Device was removed from Exec's device list.
    Removed,
    /// Device was not resident.
    Missing,
    /// Openers still use the device.
    Busy,
}

/// Remove Miggy1200's SANA-II device only when its open count is zero.
pub fn unload_miggy1200() -> UnloadStatus {
    let base = exec_base();
    // SAFETY: Forbid stabilizes the device list and open count until
    // RemDevice finishes. RemDevice may free the node; never touch it after.
    unsafe {
        exec::Forbid(base);
        let device = exec::FindName(base, &raw mut (*base).DeviceList, c"miggy1200net.device".as_ptr().cast());
        let outcome = if device.is_null() {
            UnloadStatus::Missing
        } else if (*device.cast::<t::Library>()).lib_OpenCnt != 0 {
            UnloadStatus::Busy
        } else {
            exec::RemDevice(base, device.cast());
            UnloadStatus::Removed
        };
        exec::Permit(base);
        outcome
    }
}

/// Open a Miggy1200 SANA-II unit. Every request and reply port is released on drop.
pub struct Sana2Control {
    io: IoDevice,
}

impl Sana2Control {
    /// Open the known Miggy1200 driver for control-only commands. Other SANA-II
    /// drivers may require copy callbacks even when no packets are transferred.
    pub fn open(name: &CStr, unit: u32) -> Option<Self> {
        let path = name.to_bytes();
        if path != b"DEVS:Networks/miggy1200net.device" && path != b"DEVS:Networks/nanomignet.device" {
            return None;
        }
        IoDevice::open_initialized(name, unit, |request| {
            // SAFETY: IoDevice allocated 256 bytes, exceeding IOSana2Req's 88.
            // A null buffer manager is valid for control-only commands.
            unsafe { (*request.cast::<t::IOSana2Req>()).ios2_BufferManagement = null_mut() };
        }).map(|io| Self { io })
    }

    fn command(&mut self, command: u32, stat_data: *mut c_void, packet_type: u32) -> Result<(), Error> {
        // SAFETY: all pointers belong to the caller's stack and DoIO finishes
        // before this function returns; IOSana2Req fits IoDevice's allocation.
        let code = unsafe { self.io.do_raw_io(command as u16, |request| {
            let request = request.cast::<t::IOSana2Req>();
            (*request).ios2_StatData = stat_data;
            (*request).ios2_PacketType = packet_type;
            (*request).ios2_WireError = 0;
        }) };
        if code == 0 { Ok(()) } else {
            // SAFETY: IoDevice still owns the request after synchronous DoIO.
            let request = self.io.raw_request().cast::<t::IOSana2Req>();
            Err(Error { io: code, wire: unsafe { (*request).ios2_WireError } })
        }
    }

    /// Query Ethernet capabilities and station MAC.
    pub fn query(&mut self) -> Result<DeviceQuery, Error> {
        // SAFETY: zero is valid for this NDK output structure.
        let mut query: t::Sana2DeviceQuery = unsafe { zeroed() };
        query.SizeAvailable = size_of::<t::Sana2DeviceQuery>() as u32;
        self.command(t::S2_DEVICEQUERY, (&raw mut query).cast(), 0)?;
        self.command(t::S2_GETSTATIONADDRESS, null_mut(), 0)?;
        // SAFETY: request remains owned and idle, and driver filled SrcAddr.
        let request = self.io.raw_request().cast::<t::IOSana2Req>();
        let mut mac = [0; 6];
        unsafe { core::ptr::copy_nonoverlapping(core::ptr::addr_of!((*request).ios2_SrcAddr).cast::<u8>(), mac.as_mut_ptr(), 6) };
        Ok(DeviceQuery { mtu: query.MTU, address_bits: query.AddrFieldSize, hardware_type: query.HardwareType, mac })
    }

    /// Read global packet counters.
    pub fn global_stats(&mut self) -> Result<GlobalStats, Error> {
        // SAFETY: zero is valid for this NDK output structure.
        let mut stats: t::Sana2DeviceStats = unsafe { zeroed() };
        self.command(t::S2_GETGLOBALSTATS, (&raw mut stats).cast(), 0)?;
        Ok(GlobalStats {
            received: stats.PacketsReceived,
            sent: stats.PacketsSent,
            unknown_types: stats.UnknownTypesReceived,
            overruns: stats.Overruns,
            bad_data: stats.BadData,
        })
    }

    /// Miggy1200's eight named TCP diagnostic counters, in driver order.
    /// Returns `None` if a different SANA-II device supplied incompatible IDs.
    pub fn miggy_special_stats(&mut self) -> Result<Option<[u32; 8]>, Error> {
        #[repr(C)]
        struct Special {
            header: t::Sana2SpecialStatHeader,
            records: [t::Sana2SpecialStatRecord; 8],
        }
        // SAFETY: zero is valid for both NDK output structures.
        let mut special: Special = unsafe { zeroed() };
        special.header.RecordCountMax = 8;
        self.command(t::S2_GETSPECIALSTATS, (&raw mut special).cast(), 0)?;
        if special.header.RecordCountSupplied != 8 || special.records.iter().enumerate().any(|(i, record)| record.Type != 0x8000_0001 + i as u32) {
            return Ok(None);
        }
        Ok(Some(special.records.map(|record| record.Count)))
    }

    /// Exercise packet type tracking, queued event abort, and unknown command.
    /// No packets are sent or received.
    pub fn selftest(&mut self, dos: &Dos) -> Result<(), Error> {
        const ETH_IPV4: u32 = 0x0800;
        self.command(t::S2_TRACKTYPE, null_mut(), ETH_IPV4)?;
        // SAFETY: zero is valid for this NDK output structure.
        let mut stats: t::Sana2PacketTypeStats = unsafe { zeroed() };
        let tracked = self.command(t::S2_GETTYPESTATS, (&raw mut stats).cast(), ETH_IPV4);
        let untracked = self.command(t::S2_UNTRACKTYPE, null_mut(), ETH_IPV4);
        tracked?;
        untracked?;
        let missing = self.command(t::S2_GETTYPESTATS, (&raw mut stats).cast(), ETH_IPV4);
        if missing != Err(Error { io: t::S2ERR_BAD_STATE as i8, wire: t::S2WERR_NOT_TRACKED }) {
            return Err(missing.err().unwrap_or(Error { io: 0, wire: 0 }));
        }
        for _ in 0..32 {
            // SAFETY: no payload; SendIO's pending request is aborted and
            // joined before reuse. IoDevice owns cleanup if delay unwinds.
            let (error, flags) = unsafe { self.io.send_abort_raw(t::S2_ONEVENT as u16, |request| {
                let request = request.cast::<t::IOSana2Req>();
                (*request).ios2_WireError = t::S2EVENT_BUFF;
            }, || dos.delay(1)) };
            if error != t::IOERR_ABORTED as i8 || flags & t::IOF_QUICK as u8 != 0 {
                return Err(Error { io: error, wire: flags as u32 });
            }
        }
        let unknown = self.command(0x7ffd, null_mut(), 0);
        if unknown != Err(Error { io: t::IOERR_NOCMD as i8, wire: 0 }) {
            return Err(unknown.err().unwrap_or(Error { io: 0, wire: 0 }));
        }
        Ok(())
    }
}
