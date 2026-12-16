//! Safe control attachment to Miggy1200's native netdev v1 ABI.
//!
//! This control client never starts packet delivery. Received frames therefore
//! remain driver-owned; packet and DMA ownership need separate APIs.

use crate::IoDevice;
use amiga_sys::exit::Tracked;
use amiga_sys::types as t;
use core::ffi::{CStr, c_void};
use core::fmt;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};

unsafe extern "C" fn reject_rx(_ctx: t::APTR, _frames: *const t::NetDevRxDesc, _count: u32) -> u32 { 0 }
unsafe extern "C" fn ignore_tx(_ctx: t::APTR, _cookies: *const t::APTR, _count: u32) {}

static STACK_OPS: t::NetDevStackOps = t::NetDevStackOps {
    nso_RxInput: Some(reject_rx),
    nso_TxDone: Some(ignore_tx),
    nso_LinkChange: None,
};

/// Failure to open, attach, or detach a netdev unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Device could not be opened.
    Open,
    /// Exit cleanup could not reserve an owner before attachment.
    NoMemory,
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

struct Attached {
    io: IoDevice,
    active: bool,
}

impl Attached {
    fn close(&mut self) -> Result<(), Error> {
        self.io.abort_pending();
        if !self.active { return Ok(()); }
        // SAFETY: Both commands have no data payload. No packet delivery was started.
        for command in [t::NETDEV_CMD_STOP, t::NETDEV_CMD_DETACH] {
            let (error, _) = unsafe { self.io.do_io(command, null_mut(), 0, 0) };
            if error != 0 { return Err(Error::Command(error)); }
        }
        self.active = false;
        Ok(())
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

impl NetDevControl {
    /// Opens unit and attaches with an RX hold budget of 64 and batch size 4.
    pub fn open(name: &CStr, unit: u32) -> Result<Self, Error> {
        Self::open_with(name, unit, 64, 4)
    }

    /// Opens unit with explicit RX hold budget and callback batch size.
    pub fn open_with(name: &CStr, unit: u32, rx_hold: u16, rx_batch: u16) -> Result<Self, Error> {
        let io = IoDevice::open(name, unit).ok_or(Error::Open)?;
        let mut state = Tracked::new(Attached { io, active: false }).map_err(|_| Error::NoMemory)?;
        // SAFETY: NetDevAttach contains only integers, raw pointers, and plain C arrays.
        let mut attach: t::NetDevAttach = unsafe { zeroed() };
        attach.nda_AbiVersion = t::NETDEV_ABI_VERSION as u16;
        attach.nda_RxHoldReq = rx_hold;
        attach.nda_RxBatch = rx_batch;
        attach.nda_StackCtx = null_mut();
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

    /// Stops and detaches now, reporting any driver error. Drop retries after
    /// an error; the underlying device closes after this owner releases it.
    pub fn close(&mut self) -> Result<(), Error> { self.state.close() }
}
