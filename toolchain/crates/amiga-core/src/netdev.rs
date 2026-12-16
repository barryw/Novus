//! Safe control and copied TX attachment to Miggy1200's native netdev v1 ABI.
//!
//! The control client never starts delivery. The TX client rejects RX frames
//! and keeps copied frames alive through STOP completion.

use crate::IoDevice;
use amiga_sys::exit::Tracked;
use amiga_sys::types as t;
use core::ffi::{CStr, c_void};
use core::fmt;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(feature = "alloc")]
use alloc::vec::Vec;

unsafe extern "C" fn reject_rx(_ctx: t::APTR, _frames: *const t::NetDevRxDesc, _count: u32) -> u32 { 0 }
unsafe extern "C" fn count_tx(ctx: t::APTR, cookies: *const t::APTR, count: u32) {
    // SAFETY: ATTACH gives the driver this tracked state; STOP completes every
    // callback before it returns, and DETACH precedes its destruction.
    let state = unsafe { &*ctx.cast::<Callbacks>() };
    let limit = state.limit.load(Ordering::Relaxed);
    for index in 0..count as usize {
        // SAFETY: the driver promises `count` cookie pointers for this call.
        let cookie = unsafe { *cookies.add(index) } as usize;
        if cookie >= limit as usize { state.bad.fetch_add(1, Ordering::Relaxed); }
        state.completed.fetch_add(1, Ordering::Relaxed);
    }
}

static STACK_OPS: t::NetDevStackOps = t::NetDevStackOps {
    nso_RxInput: Some(reject_rx),
    nso_TxDone: Some(count_tx),
    nso_LinkChange: None,
};

/// Failure to open, attach, or detach a netdev unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Device could not be opened.
    Open,
    /// Exit cleanup could not reserve an owner before attachment.
    NoMemory,
    /// Attachment was already closed.
    Closed,
    /// Packet delivery has not started.
    NotRunning,
    /// A TX batch remains owned until STOP returns its cookies.
    Busy,
    /// Frame size or TX batch length is invalid.
    InvalidFrame,
    /// Driver returned an invalid allocator or submission result.
    InvalidDriverResult,
    /// Device returned this `io_Error` for a control command.
    Command(i8),
    /// Attachment did not negotiate v1 or omitted required driver operations.
    InvalidAttachment,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open => f.write_str("netdev device could not be opened"),
            Self::NoMemory => f.write_str("netdev attachment owner allocation failed"),
            Self::Closed => f.write_str("netdev attachment is closed"),
            Self::NotRunning => f.write_str("netdev packet delivery is stopped"),
            Self::Busy => f.write_str("netdev TX batch is still pending"),
            Self::InvalidFrame => f.write_str("netdev frame or batch is invalid"),
            Self::InvalidDriverResult => f.write_str("netdev driver returned an invalid result"),
            Self::Command(code) => write!(f, "netdev command failed with io_Error {code}"),
            Self::InvalidAttachment => f.write_str("netdev attachment has invalid v1 fields"),
        }
    }
}

impl core::error::Error for Error {}

/// Capabilities returned by the driver at attachment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    /// Driver's highest supported ABI version.
    pub abi_version: u16,
    /// Negotiated maximum payload size.
    pub mtu: u16,
    /// Station MAC address.
    pub mac: [u8; 6],
    /// Maximum TX segments per packet.
    pub tx_max_segs: u16,
    /// `NDCF_*` bit flags.
    pub features: u32,
    /// Hardware TX ring depth.
    pub tx_ring_slots: u16,
    /// Hardware RX ring depth.
    pub rx_ring_slots: u16,
    /// Required TX segment alignment.
    pub tx_align: u16,
    /// Maximum outstanding TX cookies.
    pub tx_in_flight_max: u16,
    /// Total buffers in the driver's RX pool.
    pub rx_pool_bufs: u32,
}

/// Current link state, as reported by the driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    /// Link has carrier.
    pub up: bool,
    /// Driver reports full duplex.
    pub full_duplex: bool,
    /// Negotiated speed; zero when unavailable.
    pub speed_mbps: u16,
}

/// Counters since attachment. Packet counters are 64-bit; hardware loss
/// counters are 32-bit in netdev v1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stats {
    /// Received packets.
    pub rx_packets: u64,
    /// Received bytes.
    pub rx_bytes: u64,
    /// Frames rejected due to CRC, length, or transfer errors.
    pub rx_errors: u64,
    /// Frames dropped by software or backpressure.
    pub rx_dropped: u64,
    /// Transmitted packets.
    pub tx_packets: u64,
    /// Transmitted bytes.
    pub tx_bytes: u64,
    /// Transmission errors.
    pub tx_errors: u64,
    /// Accepted packets never sent, including those stopped before transmission.
    pub tx_dropped: u64,
    /// Frames lost because hardware receive ring was full.
    pub rx_overruns: u32,
    /// Frames lost because hardware receive FIFO overflowed.
    pub rx_fifo_overflows: u32,
}

/// TX cookies returned by STOP after one copied batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TxCompletion {
    /// Descriptors accepted by driver from front of submitted batch.
    pub accepted: u32,
    /// Cookies delivered before STOP returned.
    pub completed: u32,
    /// Completion cookies outside submitted batch.
    pub bad_cookies: u32,
}

fn counter(value: t::NetDevU64) -> u64 {
    (u64::from(value.ndu_Hi) << 32) | u64::from(value.ndu_Lo)
}

struct Callbacks {
    limit: AtomicU32,
    completed: AtomicU32,
    bad: AtomicU32,
}

struct PendingTx {
    ptr: t::APTR,
    size: u32,
    accepted: u32,
}

struct Attached {
    io: IoDevice,
    callbacks: Tracked<Callbacks>,
    drv_ctx: t::APTR,
    drv_ops: *const t::NetDevDrvOps,
    pending: Option<PendingTx>,
    running: bool,
    active: bool,
}

impl Attached {
    fn close(&mut self) -> Result<(), Error> {
        self.io.abort_pending();
        if !self.active { return Ok(()); }
        self.stop()?;
        // SAFETY: STOP returned all callbacks; no frame memory remains live.
        let (error, _) = unsafe { self.io.do_io(t::NETDEV_CMD_DETACH, null_mut(), 0, 0) };
        if error != 0 { return Err(Error::Command(error)); }
        self.active = false;
        Ok(())
    }

    fn stop(&mut self) -> Result<TxCompletion, Error> {
        if !self.active { return Err(Error::Closed); }
        // SAFETY: STOP has no payload and completes every accepted TX cookie
        // before replying, so pending frame memory can be freed afterward.
        let (error, _) = unsafe { self.io.do_io(t::NETDEV_CMD_STOP, null_mut(), 0, 0) };
        if error != 0 { return Err(Error::Command(error)); }
        self.running = false;
        let result = TxCompletion {
            accepted: self.pending.as_ref().map_or(0, |p| p.accepted),
            completed: self.callbacks.completed.load(Ordering::Relaxed),
            bad_cookies: self.callbacks.bad.load(Ordering::Relaxed),
        };
        if let Some(pending) = self.pending.take() {
            // SAFETY: the allocator belongs to this attached unit and STOP
            // has returned every cookie that could reference this memory.
            unsafe { ((*self.drv_ops).ndo_DmaFree.unwrap())(self.drv_ctx, pending.ptr, pending.size) };
        }
        self.callbacks.limit.store(0, Ordering::Relaxed);
        self.callbacks.completed.store(0, Ordering::Relaxed);
        self.callbacks.bad.store(0, Ordering::Relaxed);
        Ok(result)
    }
}

impl Drop for Attached {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

/// An attached netdev unit for control inspection, stopped and detached on
/// drop or program exit. Packet delivery is never started by this type.
pub struct NetDevControl {
    state: Tracked<Attached>,
    caps: Capabilities,
}

/// TX-only session. Frames are copied into driver-allocated memory and remain
/// owned through STOP, including when a program exits without dropping this
/// value. Incoming frames are refused to the driver.
#[cfg(feature = "alloc")]
pub struct NetDevTx {
    control: NetDevControl,
}

#[cfg(feature = "alloc")]
impl NetDevTx {
    /// Opens a unit with the default receive hold and batch settings.
    pub fn open(name: &CStr, unit: u32) -> Result<Self, Error> {
        NetDevControl::open(name, unit).map(|control| Self { control })
    }

    /// Returns capabilities negotiated at ATTACH.
    pub fn capabilities(&self) -> Capabilities { self.control.capabilities() }

    /// Reads current link state.
    pub fn link(&mut self) -> Result<Link, Error> { self.control.link() }

    /// Starts packet delivery. RX frames are refused, not retained.
    pub fn start(&mut self) -> Result<(), Error> {
        let state = &mut *self.control.state;
        if !state.active { return Err(Error::Closed); }
        if state.pending.is_some() { return Err(Error::Busy); }
        // SAFETY: START has no payload; tracked state and callbacks remain live.
        let (error, _) = unsafe { state.io.do_io(t::NETDEV_CMD_START, null_mut(), 0, 0) };
        if error != 0 { return Err(Error::Command(error)); }
        state.running = true;
        Ok(())
    }

    /// Copies complete Ethernet frames into one driver allocation, then
    /// stages them in order. Caller may `kick` to transmit or `stop` to return
    /// queued cookies without publishing them. One batch may be pending.
    pub fn submit_copy(&mut self, frames: &[&[u8]]) -> Result<u32, Error> {
        let state = &mut *self.control.state;
        if !state.active { return Err(Error::Closed); }
        if !state.running { return Err(Error::NotRunning); }
        if state.pending.is_some() { return Err(Error::Busy); }
        let count = u32::try_from(frames.len()).map_err(|_| Error::InvalidFrame)?;
        if count == 0 { return Err(Error::InvalidFrame); }
        let align = u32::from(self.control.caps.tx_align.max(64));
        if !align.is_power_of_two() { return Err(Error::InvalidAttachment); }
        let mut total = 0u32;
        for frame in frames {
            if frame.len() < 14 || frame.len() > usize::from(self.control.caps.mtu) + 14 {
                return Err(Error::InvalidFrame);
            }
            let stride = u32::try_from(frame.len()).map_err(|_| Error::InvalidFrame)?
                .checked_add(align - 1).ok_or(Error::InvalidFrame)? & !(align - 1);
            total = total.checked_add(stride).ok_or(Error::InvalidFrame)?;
        }
        let mut sgs = Vec::<t::NetDevSg>::new();
        let mut descs = Vec::<t::NetDevTxDesc>::new();
        sgs.try_reserve_exact(frames.len()).map_err(|_| Error::NoMemory)?;
        descs.try_reserve_exact(frames.len()).map_err(|_| Error::NoMemory)?;
        // SAFETY: v1 table was validated at ATTACH. Allocation belongs to
        // this unit and is kept in tracked state before any packet is staged.
        let ptr = unsafe { ((*state.drv_ops).ndo_DmaAlloc.unwrap())(state.drv_ctx, total, align) };
        if ptr.is_null() { return Err(Error::NoMemory); }
        state.pending = Some(PendingTx { ptr, size: total, accepted: 0 });
        if (ptr as usize) & (align as usize - 1) != 0 {
            state.stop()?;
            return Err(Error::InvalidDriverResult);
        }
        let mut offset = 0usize;
        for frame in frames {
            // SAFETY: checked total covers every rounded-up stride, and the
            // driver allocation is live until STOP completes all cookies.
            let dest = unsafe { ptr.cast::<u8>().add(offset) };
            unsafe { core::ptr::copy_nonoverlapping(frame.as_ptr(), dest, frame.len()) };
            sgs.push(t::NetDevSg { nsg_Data: dest.cast(), nsg_Len: frame.len() as u32 });
            offset += (frame.len() + align as usize - 1) & !(align as usize - 1);
        }
        for index in 0..frames.len() {
            descs.push(t::NetDevTxDesc {
                ntd_Segs: unsafe { sgs.as_ptr().add(index) },
                ntd_NumSegs: 1, ntd_Flags: 0, ntd_CsumStart: 0,
                ntd_CsumOffset: 0, ntd_VlanTci: 0,
                ntd_Cookie: index as t::APTR,
            });
        }
        state.callbacks.limit.store(count, Ordering::Relaxed);
        state.callbacks.completed.store(0, Ordering::Relaxed);
        state.callbacks.bad.store(0, Ordering::Relaxed);
        // SAFETY: descriptor and SG arrays remain live through this call;
        // segment data remains in the tracked DMA allocation until STOP.
        let accepted = unsafe { ((*state.drv_ops).ndo_TxSubmit.unwrap())(state.drv_ctx, descs.as_ptr(), count) };
        if accepted < 0 || accepted as u32 > count {
            state.stop()?;
            return Err(Error::InvalidDriverResult);
        }
        state.pending.as_mut().unwrap().accepted = accepted as u32;
        Ok(accepted as u32)
    }

    /// Publishes staged packets to hardware.
    pub fn kick(&mut self) -> Result<(), Error> {
        let state = &mut *self.control.state;
        if !state.active { return Err(Error::Closed); }
        if !state.running { return Err(Error::NotRunning); }
        if state.pending.is_none() { return Err(Error::InvalidFrame); }
        // SAFETY: attached v1 driver table stays live; staged data remains
        // owned until STOP returns every completion.
        unsafe { ((*state.drv_ops).ndo_TxKick.unwrap())(state.drv_ctx) };
        Ok(())
    }

    /// Quiesces driver, joins all accepted cookies, and frees frame memory.
    pub fn stop(&mut self) -> Result<TxCompletion, Error> { self.control.state.stop() }

    /// Reads counters since attachment.
    pub fn stats(&mut self) -> Result<Stats, Error> { self.control.stats() }

    /// Stops and detaches this session now.
    pub fn close(&mut self) -> Result<(), Error> { self.control.close() }
}

impl NetDevControl {
    /// Opens unit and attaches with an RX hold budget of 64 and batch size 4.
    pub fn open(name: &CStr, unit: u32) -> Result<Self, Error> {
        Self::open_with(name, unit, 64, 4)
    }

    /// Opens unit with explicit RX hold budget and callback batch size.
    pub fn open_with(name: &CStr, unit: u32, rx_hold: u16, rx_batch: u16) -> Result<Self, Error> {
        let io = IoDevice::open(name, unit).ok_or(Error::Open)?;
        let mut callbacks = Tracked::new(Callbacks {
            limit: AtomicU32::new(0),
            completed: AtomicU32::new(0),
            bad: AtomicU32::new(0),
        }).map_err(|_| Error::NoMemory)?;
        let callback_ctx = (&raw mut *callbacks).cast::<c_void>();
        let mut state = Tracked::new(Attached {
            io, callbacks, drv_ctx: null_mut(), drv_ops: null(),
            pending: None, running: false, active: false,
        }).map_err(|_| Error::NoMemory)?;
        // SAFETY: NetDevAttach contains only integers, raw pointers, and plain C arrays.
        let mut attach: t::NetDevAttach = unsafe { zeroed() };
        attach.nda_AbiVersion = t::NETDEV_ABI_VERSION as u16;
        attach.nda_RxHoldReq = rx_hold;
        attach.nda_RxBatch = rx_batch;
        attach.nda_StackCtx = callback_ctx;
        attach.nda_StackOps = &STACK_OPS;
        // SAFETY: The driver may write only the complete live attachment value;
        // STACK_OPS is static and this synchronous request outlives DoIO.
        let (error, _) = unsafe {
            state.io.do_io(t::NETDEV_CMD_ATTACH, (&raw mut attach).cast::<c_void>(), size_of::<t::NetDevAttach>() as u32, 0)
        };
        if error != 0 { return Err(Error::Command(error)); }
        state.active = true;
        if attach.nda_AbiVersion != 1 || attach.nda_DrvOps == null() || attach.nda_Caps.ndc_AbiVersion < 1 {
            return Err(Error::InvalidAttachment);
        }
        // SAFETY: ATTACH succeeded and the v1 driver table stays live until DETACH.
        let ops = unsafe { &*attach.nda_DrvOps };
        if ops.ndo_TxSubmit.is_none() || ops.ndo_TxKick.is_none() ||
            ops.ndo_DmaAlloc.is_none() || ops.ndo_DmaFree.is_none() ||
            ops.ndo_RxRelease.is_none() { return Err(Error::InvalidAttachment); }
        state.drv_ctx = attach.nda_DrvCtx;
        state.drv_ops = attach.nda_DrvOps;
        let caps = attach.nda_Caps;
        Ok(Self {
            state,
            caps: Capabilities {
                abi_version: caps.ndc_AbiVersion,
                mtu: caps.ndc_Mtu,
                mac: caps.ndc_Mac,
                tx_max_segs: caps.ndc_TxMaxSegs,
                features: caps.ndc_Features,
                tx_ring_slots: caps.ndc_TxRingSlots,
                rx_ring_slots: caps.ndc_RxRingSlots,
                tx_align: caps.ndc_TxAlign,
                tx_in_flight_max: caps.ndc_TxInFlightMax,
                rx_pool_bufs: caps.ndc_RxPoolBufs,
            },
        })
    }

    /// Returns capability values copied from successful attachment.
    pub fn capabilities(&self) -> Capabilities { self.caps }

    /// Reads link state without starting packet delivery.
    pub fn link(&mut self) -> Result<Link, Error> {
        if !self.state.active { return Err(Error::Closed); }
        let mut raw = t::NetDevLinkState { ndls_Flags: 0, ndls_SpeedMbps: 0 };
        // SAFETY: The synchronous command writes only this live output struct.
        let (error, _) = unsafe {
            self.state.io.do_io(t::NETDEV_CMD_GET_LINK, (&raw mut raw).cast(), size_of::<t::NetDevLinkState>() as u32, 0)
        };
        if error != 0 { return Err(Error::Command(error)); }
        Ok(Link {
            up: raw.ndls_Flags & t::NDLF_UP as u16 != 0,
            full_duplex: raw.ndls_Flags & t::NDLF_FULL_DUPLEX as u16 != 0,
            speed_mbps: raw.ndls_SpeedMbps,
        })
    }

    /// Reads counters since attachment without starting packet delivery.
    pub fn stats(&mut self) -> Result<Stats, Error> {
        if !self.state.active { return Err(Error::Closed); }
        // SAFETY: NetDevStats contains only plain integers and arrays.
        let mut raw: t::NetDevStats = unsafe { zeroed() };
        // SAFETY: The synchronous command writes only this live output struct.
        let (error, _) = unsafe {
            self.state.io.do_io(t::NETDEV_CMD_GET_STATS, (&raw mut raw).cast(), size_of::<t::NetDevStats>() as u32, 0)
        };
        if error != 0 { return Err(Error::Command(error)); }
        Ok(Stats {
            rx_packets: counter(raw.nds_RxPackets),
            rx_bytes: counter(raw.nds_RxBytes),
            rx_errors: counter(raw.nds_RxErrors),
            rx_dropped: counter(raw.nds_RxDropped),
            tx_packets: counter(raw.nds_TxPackets),
            tx_bytes: counter(raw.nds_TxBytes),
            tx_errors: counter(raw.nds_TxErrors),
            tx_dropped: counter(raw.nds_TxDropped),
            rx_overruns: raw.nds_RxOverruns,
            rx_fifo_overflows: raw.nds_RxFifoOvfl,
        })
    }

    /// Stops and detaches now, reporting any driver error. Drop retries after
    /// an error; the underlying device closes after this owner releases it.
    pub fn close(&mut self) -> Result<(), Error> { self.state.close() }
}
