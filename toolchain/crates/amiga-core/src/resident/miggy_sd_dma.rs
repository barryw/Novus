// SPDX-License-Identifier: GPL-2.0-only
//! Owned Miggy1200 storage DMA. The unit runtime drains a transfer before it
//! releases the shared bus, including when its handler panics.

use super::miggy_sd_bus::HeldSdBus;
use super::miggy_sd_bus::{MiggySdBus, MiggySdBusError};
use super::units::Request;
use crate::miggy_sd_dma_policy::{chip_address_ok, direct_address_ok};
use amiga_sys::{exec, exec_base, types as t};
use core::mem::{MaybeUninit, size_of};
use core::ptr::{self, null_mut};

const REG_BASE: usize = 0x00b8_0140;
const REG_LBA: usize = 4;
const REG_ID: usize = 0;
const REG_VERSION: usize = 2;
const REG_DST: usize = 8;
const REG_COUNT: usize = 12;
const REG_START: usize = 14;
const REG_STATUS: usize = 16;
const REG_UNIT: usize = 18;
const REG_LIMIT_HI: usize = 20;
const REG_LIMIT_LO: usize = 22;
const REG_CD_PRESENT_HI: usize = 24;
const REG_CD_PRESENT_LO: usize = 26;
const REG_CD_SIGNATURE: usize = 32;
const REG_CD_GENERATION: usize = 34;
const BOUNCE_BYTES: usize = 4096;
const SECTOR_BYTES: usize = 512;
const DIRECT_BYTES: usize = 65_536;
const DMA_READ_FROM_RAM: u32 = 8;
const DMA_NO_MODIFY: u32 = 4;

/// Borrowed services of one Exec unit task. Only the runtime constructs this
/// token. It stays on its owning task and cannot outlive the current request.
pub struct DmaWorker<'a> {
    pub(super) bus: &'a mut HeldSdBus,
    pub(super) timer: &'a mut WorkerTimer,
}

pub(super) struct WorkerTimer {
    port: *mut t::MsgPort,
    request: *mut t::timerequest,
}

impl WorkerTimer {
    pub(super) const fn new() -> Self {
        Self {
            port: null_mut(),
            request: null_mut(),
        }
    }

    pub(super) fn sleep_us(&mut self, microseconds: u32) -> Result<(), i8> {
        if !(1..1_000_000).contains(&microseconds) {
            return Err(t::IOERR_BADLENGTH as i8);
        }
        self.ensure_open()?;
        // SAFETY: only the unit task touches this request; DoIO completes it
        // before the next use or worker teardown.
        unsafe {
            let request = &mut *self.request;
            request.tr_node.io_Command = t::TR_ADDREQUEST as u16;
            request.tr_time = t::timeval {
                tv_secs: 0,
                tv_micro: microseconds,
            };
            let error = exec::DoIO(exec_base(), &raw mut request.tr_node);
            if error == 0 { Ok(()) } else { Err(error) }
        }
    }

    pub(super) fn ensure_open(&mut self) -> Result<(), i8> {
        if !self.request.is_null() {
            return Ok(());
        }
        // SAFETY: only the unit task touches this request; DoIO completes it
        // before the next use or worker teardown.
        unsafe {
            let base = exec_base();
            let port = exec::CreateMsgPort(base);
            if port.is_null() {
                return Err(t::IOERR_OPENFAIL as i8);
            }
            let request = exec::CreateIORequest(base, port, size_of::<t::timerequest>() as u32)
                .cast::<t::timerequest>();
            if request.is_null() {
                exec::DeleteMsgPort(base, port);
                return Err(t::IOERR_OPENFAIL as i8);
            }
            if exec::OpenDevice(
                base,
                c"timer.device".as_ptr().cast(),
                t::UNIT_MICROHZ,
                &raw mut (*request).tr_node,
                0,
            ) != 0
            {
                exec::DeleteIORequest(base, (&raw mut (*request).tr_node).cast());
                exec::DeleteMsgPort(base, port);
                return Err(t::IOERR_OPENFAIL as i8);
            }
            self.port = port;
            self.request = request;
        }
        Ok(())
    }

    // A dedicated request and port keep the periodic wake independent of DMA's synchronous timer.
    pub(super) fn arm_poll(&mut self) {
        unsafe {
            let r = &mut *self.request;
            r.tr_node.io_Command = t::TR_ADDREQUEST as u16;
            r.tr_time = t::timeval { tv_secs: 1, tv_micro: 0 };
            exec::SendIO(exec_base(), &raw mut r.tr_node);
        }
    }

    pub(super) fn signal_mask(&self) -> u32 {
        unsafe { 1 << (*self.port).mp_SigBit }
    }

    pub(super) fn poll_elapsed(&mut self) -> bool {
        unsafe {
            let io = &raw mut (*self.request).tr_node;
            if exec::CheckIO(exec_base(), io).is_null() { return false; }
            exec::WaitIO(exec_base(), io);
        }
        self.arm_poll();
        true
    }

    pub(super) fn stop_poll(&mut self) {
        unsafe {
            let io = &raw mut (*self.request).tr_node;
            exec::AbortIO(exec_base(), io);
            exec::WaitIO(exec_base(), io);
        }
        self.close();
    }

    pub(super) fn close(&mut self) {
        if self.request.is_null() {
            return;
        }
        // SAFETY: the unit worker has finished every synchronous timer I/O.
        // It owns the signal allocated by CreateMsgPort until this call.
        unsafe {
            let base = exec_base();
            exec::CloseDevice(base, &raw mut (*self.request).tr_node);
            exec::DeleteIORequest(base, (&raw mut (*self.request).tr_node).cast());
            exec::DeleteMsgPort(base, self.port);
        }
        self.request = null_mut();
        self.port = null_mut();
    }
}

/// Failure to construct a DMA transport for one resident unit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MiggySdDmaError {
    /// The requested SD unit is neither 0 nor 1.
    InvalidUnit,
    /// Shared DMA register-bank semaphore could not be attached.
    Bus(MiggySdBusError),
    /// Exec could not reserve the Chip RAM bounce buffer.
    NoChipMemory,
    /// The Miggy1200 storage register bank is absent or unsupported.
    NoSdHardware,
    /// FPGA storage registers lack the expected CD selector.
    NoCdHardware,
}

/// One owned Chip RAM bounce buffer and reference to the shared register bus.
/// Keep this value in unit state. Its `Drop` runs after the worker has stopped.
pub struct MiggySdDma {
    unit: u16,
    bus: MiggySdBus,
    bounce: *mut u8,
}

/// Media snapshot from the CD selector, in 512-byte transport sectors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MiggyCdMedia {
    /// Selector generation; pass this back for generation-checked reads.
    pub generation: u16,
    /// Zero when no complete 2048-byte CD block is selected.
    pub sectors: u32,
}

/// DMA state held by the resident unit, outside the panic-skipped handler
/// stack. A request is never replied while hardware can still write its data.
pub(super) struct ActiveDma {
    address: *mut u8,
    length: u32,
    requested: u32,
    flags: u32,
    poll_us: u32,
    prepared: bool,
    started: bool,
}

impl ActiveDma {
    pub(super) const fn new() -> Self {
        Self {
            address: null_mut(),
            length: 0,
            requested: 0,
            flags: 0,
            poll_us: 500,
            prepared: false,
            started: false,
        }
    }

    fn prepare(&mut self, address: *mut u8, length: u32, flags: u32, poll_us: u32) -> usize {
        self.address = address;
        self.length = length;
        self.requested = length;
        self.flags = flags;
        self.poll_us = poll_us;
        self.started = false;
        // SAFETY: caller holds an owned slice or the unit's Chip allocation.
        // The runtime retains both until recover pairs this call with PostDMA.
        let physical =
            unsafe { exec::CachePreDMA(exec_base(), address.cast(), &raw mut self.length, flags) };
        self.prepared = true;
        physical as usize
    }

    pub(super) fn recover(&mut self, timer: &mut WorkerTimer) {
        if !self.prepared {
            return;
        }
        if self.started {
            drain_dma(timer, self.poll_us);
        }
        // SAFETY: prepare made exactly one CachePreDMA call, and any started
        // DMA has stopped before this post. NoModify applies before START.
        unsafe {
            exec::CachePostDMA(
                exec_base(),
                self.address.cast(),
                &raw mut self.requested,
                self.flags | if self.started { 0 } else { DMA_NO_MODIFY },
            );
        }
        *self = Self::new();
    }
}

impl MiggySdDma {
    /// Open SD unit 0 or 1. All later requests use that same unit.
    pub fn open_sd(unit: u32) -> Result<Self, MiggySdDmaError> {
        if unit > 1 {
            return Err(MiggySdDmaError::InvalidUnit);
        }
        if reg_read(REG_ID) != 0x5344 || reg_read(REG_VERSION) != 2 {
            return Err(MiggySdDmaError::NoSdHardware);
        }
        Self::allocate(unit as u16)
    }

    fn allocate(unit: u16) -> Result<Self, MiggySdDmaError> {
        let bus = MiggySdBus::open().map_err(MiggySdDmaError::Bus)?;
        // SAFETY: Exec allocation stays owned by this value until Drop.
        let bounce = unsafe {
            exec::AllocMem(
                exec_base(),
                BOUNCE_BYTES as u32,
                t::MEMF_CHIP | t::MEMF_PUBLIC,
            )
        }
        .cast::<u8>();
        if bounce.is_null() {
            return Err(MiggySdDmaError::NoChipMemory);
        }
        Ok(Self { unit, bus, bounce })
    }

    /// Verify CD register identity before allocating a resident transport.
    pub fn open_cd() -> Result<Self, MiggySdDmaError> {
        if reg_read(REG_ID) != 0x5344
            || reg_read(REG_VERSION) != 2
            || reg_read(REG_CD_SIGNATURE) != 0x4344
        {
            return Err(MiggySdDmaError::NoCdHardware);
        }
        Self::allocate(2)
    }

    /// Whether this transport owns the read-only CD selector.
    pub fn is_cd(&self) -> bool {
        self.unit == 2
    }

    /// Select one SD unit and read its sector limit under the shared bus lock.
    /// Call from the unit worker before accepting its first opener.
    pub fn sd_sectors(&self, worker: &mut DmaWorker<'_>) -> Result<u32, i8> {
        if self.is_cd() {
            return Err(t::TDERR_BadUnitNum as i8);
        }
        worker
            .bus
            .with_lock(&self.bus, || {
                if reg_read(REG_ID) != 0x5344 || reg_read(REG_VERSION) != 2 {
                    return Err(t::IOERR_OPENFAIL as i8);
                }
                reg_write(REG_UNIT, self.unit);
                let sectors =
                    (u32::from(reg_read(REG_LIMIT_HI)) << 16) | u32::from(reg_read(REG_LIMIT_LO));
                if sectors == 0 {
                    return Err(t::TDERR_BadUnitNum as i8);
                }
                Ok(sectors)
            })
            .map_err(|_| t::IOERR_ABORTED as i8)?
    }

    /// Read CD presence and generation under the shared DMA register lock.
    pub fn cd_media(&self, worker: &mut DmaWorker<'_>) -> Result<MiggyCdMedia, i8> {
        if !self.is_cd() {
            return Err(t::TDERR_BadUnitNum as i8);
        }
        worker
            .bus
            .with_lock(&self.bus, || {
                if reg_read(REG_ID) != 0x5344
                    || reg_read(REG_VERSION) != 2
                    || reg_read(REG_CD_SIGNATURE) != 0x4344
                {
                    return Err(t::IOERR_OPENFAIL as i8);
                }
                reg_write(REG_UNIT, 2);
                let generation = reg_read(REG_CD_GENERATION);
                let sectors =
                    (u32::from(reg_read(REG_LIMIT_HI)) << 16) | u32::from(reg_read(REG_LIMIT_LO));
                let present = reg_read(REG_CD_PRESENT_HI) != 0 || reg_read(REG_CD_PRESENT_LO) != 0;
                Ok(MiggyCdMedia {
                    generation,
                    sectors: if present && sectors != 0 && sectors & 3 == 0 {
                        sectors
                    } else {
                        0
                    },
                })
            })
            .map_err(|_| t::IOERR_ABORTED as i8)?
    }

    /// Eject the currently selected ISO, returning whether media was present.
    /// An empty drive succeeds without contacting firmware. A busy mailbox or
    /// a disc still present after acknowledgement returns TDERR_DriveInUse.
    pub fn eject_cd(&self, worker: &mut DmaWorker<'_>) -> Result<bool, i8> {
        if !self.is_cd() { return Err(t::IOERR_NOCMD as i8); }
        if self.cd_media(worker)?.sectors == 0 { return Ok(false); }
        super::miggy_companion::eject(worker.timer)?;
        if self.cd_media(worker)?.sectors != 0 { return Err(t::TDERR_DriveInUse as i8); }
        Ok(true)
    }

    /// Query CD media from a normal queued device request.
    pub fn cd_media_request(&self, request: &mut Request) -> Result<MiggyCdMedia, i8> {
        let mut worker = request.dma_worker().ok_or(t::IOERR_ABORTED as i8)?;
        self.cd_media(&mut worker)
    }

    /// Read complete 512-byte sectors into a borrowed buffer.
    /// `generation` is required for CD unit 2.
    pub fn read_blocks(
        &mut self,
        worker: &mut DmaWorker<'_>,
        generation: Option<u16>,
        lba: u32,
        sector_limit: u32,
        data: &mut [u8],
    ) -> Result<(), i8> {
        self.transfer(
            worker,
            generation,
            lba,
            sector_limit,
            data.as_mut_ptr(),
            data.len(),
            false,
        )
    }

    /// Read into an Exec output buffer whose previous bytes may be uninitialized.
    pub fn read_blocks_into(
        &mut self,
        worker: &mut DmaWorker<'_>,
        generation: Option<u16>,
        lba: u32,
        sector_limit: u32,
        data: &mut [MaybeUninit<u8>],
    ) -> Result<(), i8> {
        self.transfer(
            worker,
            generation,
            lba,
            sector_limit,
            data.as_mut_ptr().cast(),
            data.len(),
            false,
        )
    }

    /// Write complete SD sectors through Chip RAM; CD unit 2 is read only.
    pub fn write_blocks(
        &mut self,
        worker: &mut DmaWorker<'_>,
        lba: u32,
        sector_limit: u32,
        data: &[u8],
    ) -> Result<(), i8> {
        if self.is_cd() {
            return Err(t::TDERR_WriteProt as i8);
        }
        self.transfer(
            worker,
            None,
            lba,
            sector_limit,
            data.as_ptr().cast_mut(),
            data.len(),
            true,
        )
    }

    fn transfer(
        &mut self,
        worker: &mut DmaWorker<'_>,
        generation: Option<u16>,
        lba: u32,
        sector_limit: u32,
        data: *mut u8,
        length: usize,
        writing: bool,
    ) -> Result<(), i8> {
        let unit = self.unit;
        if generation.is_some() != self.is_cd()
            || length == 0
            || length % SECTOR_BYTES != 0
            || data.is_null()
        {
            return Err(t::IOERR_BADADDRESS as i8);
        }
        let count = u32::try_from(length / SECTOR_BYTES).map_err(|_| t::IOERR_BADLENGTH as i8)?;
        if lba >= sector_limit || count > sector_limit - lba {
            return Err(t::IOERR_BADADDRESS as i8);
        }
        let timer = &mut *worker.timer;
        timer.ensure_open().map_err(|_| t::IOERR_ABORTED as i8)?;
        let bounce = self.bounce;
        worker
            .bus
            .with_lock(&self.bus, || {
                drain_dma(timer, 500);
                if generation.is_some_and(|expected| reg_read(REG_CD_GENERATION) != expected) {
                    return Err(t::TDERR_DiskChanged as i8);
                }
                reg_write(REG_UNIT, unit);
                let limit =
                    (u32::from(reg_read(REG_LIMIT_HI)) << 16) | u32::from(reg_read(REG_LIMIT_LO));
                if lba >= limit || count > limit - lba {
                    return Err(t::IOERR_BADADDRESS as i8);
                }
                let mut active = ActiveDma::new();
                // Keep the cache mapping, bus and borrowed data live across a
                // resident panic. No requester or stack buffer is released early.
                let result = super::catch(|| {
                    transfer_locked(
                        &mut active,
                        timer,
                        bounce,
                        unit,
                        generation,
                        lba,
                        count,
                        data,
                        writing,
                    )
                });
                active.recover(timer);
                result.expect("storage DMA panicked")
            })
            .map_err(|_| t::IOERR_ABORTED as i8)?
    }
}

fn transfer_locked(
    active: &mut ActiveDma,
    timer: &mut WorkerTimer,
    bounce: *mut u8,
    unit: u16,
    generation: Option<u16>,
    lba: u32,
    count: u32,
    data: *mut u8,
    writing: bool,
) -> Result<(), i8> {
    let mut cursor = data;
    let mut remaining = count;
    let mut sector = lba;
    while remaining != 0 {
        // Writes to the descriptor are ignored while engine is BUSY.
        drain_dma(timer, 500);
        let proposed = remaining.min((DIRECT_BYTES / SECTOR_BYTES) as u32);
        let mut blocks = proposed;
        let mut bytes = blocks as usize * SECTOR_BYTES;
        let mut physical = 0usize;
        let mut direct = false;
        if !writing && fast_endpoints(cursor, bytes) {
            physical = active.prepare(
                cursor,
                bytes as u32,
                0,
                if proposed == 1 { 100 } else { 500 },
            );
            if direct_address_ok(physical, active.length as usize, bytes) {
                direct = true;
            } else {
                active.recover(timer);
            }
        }
        if !direct {
            blocks = blocks.min((BOUNCE_BYTES / SECTOR_BYTES) as u32);
            bytes = blocks as usize * SECTOR_BYTES;
            if writing {
                // SAFETY: validated data length includes this chunk;
                // unit-owned bounce is disjoint from caller data.
                unsafe {
                    ptr::copy_nonoverlapping(cursor, bounce, bytes);
                }
            }
            physical = active.prepare(
                bounce,
                bytes as u32,
                if writing { DMA_READ_FROM_RAM } else { 0 },
                if blocks == 1 && !writing { 100 } else { 500 },
            );
            if !chip_address_ok(physical, active.length as usize, bytes) {
                active.recover(timer);
                return Err(t::IOERR_BADADDRESS as i8);
            }
        }
        if let Some(expected) = generation {
            if reg_read(REG_CD_GENERATION) != expected {
                active.recover(timer);
                return Err(t::TDERR_DiskChanged as i8);
            }
        }
        let word_address = ((physical & 0x01ff_ffff) >> 1) + if direct { 0x10_0000 } else { 0 };
        reg_write(REG_UNIT, unit);
        reg_long(REG_LBA, sector);
        reg_long(REG_DST, word_address as u32);
        reg_write(REG_COUNT, blocks as u16);
        let control = (if writing { 3 } else { 1 }) | if direct { 0 } else { 4 };
        let result = run_dma(active, timer, control);
        active.recover(timer);
        if result.is_err() {
            return result;
        }
        if let Some(expected) = generation {
            if reg_read(REG_CD_GENERATION) != expected {
                return Err(t::TDERR_DiskChanged as i8);
            }
        }
        if !writing && !direct {
            // SAFETY: PostDMA completed and the validated caller slice
            // includes the full chunk.
            unsafe {
                ptr::copy_nonoverlapping(bounce, cursor, bytes);
            }
        }
        // SAFETY: checked total length and sector count bound each chunk.
        cursor = unsafe { cursor.add(bytes) };
        sector += blocks;
        remaining -= blocks;
    }
    Ok(())
}

impl Drop for MiggySdDma {
    fn drop(&mut self) {
        // SAFETY: resident runtime drained all DMA before dropping unit state.
        unsafe {
            exec::FreeMem(exec_base(), self.bounce.cast(), BOUNCE_BYTES as u32);
        }
    }
}

fn fast_endpoints(address: *mut u8, bytes: usize) -> bool {
    let last = address.wrapping_add(bytes - 1);
    // SAFETY: both addresses are within the validated caller slice.
    unsafe {
        exec::TypeOfMem(exec_base(), address.cast()) & t::MEMF_FAST != 0
            && exec::TypeOfMem(exec_base(), last.cast()) & t::MEMF_FAST != 0
    }
}

fn reg_read(offset: usize) -> u16 {
    // SAFETY: only the claimed unit worker reads Miggy1200's register bank.
    unsafe { ptr::read_volatile((REG_BASE + offset) as *const u16) }
}

fn reg_write(offset: usize, value: u16) {
    // SAFETY: caller owns the shared bus; registers are 16-bit aligned.
    unsafe { ptr::write_volatile((REG_BASE + offset) as *mut u16, value) }
}

fn reg_long(offset: usize, value: u32) {
    reg_write(offset, (value >> 16) as u16);
    reg_write(offset + 2, value as u16);
}

fn wait_status(timer: &mut WorkerTimer, mask: u16, set: bool, retries: u32, poll_us: u32) -> bool {
    for _ in 0..32 {
        if (reg_read(REG_STATUS) & mask != 0) == set {
            return true;
        }
    }
    for _ in 0..retries * (500 / poll_us) {
        if timer.sleep_us(poll_us).is_err() {
            return false;
        }
        if (reg_read(REG_STATUS) & mask != 0) == set {
            return true;
        }
    }
    false
}

fn drain_dma(timer: &mut WorkerTimer, poll_us: u32) {
    // Hardware has no cancel. A stuck engine must retain buffer, bus, and
    // request until a machine reset rather than permit a late DMA overwrite.
    while !wait_status(timer, 1, false, 20_000, poll_us) {}
}

fn run_dma(active: &mut ActiveDma, timer: &mut WorkerTimer, control: u16) -> Result<(), i8> {
    for _ in 0..3 {
        if !wait_status(timer, 16, false, 20_000, active.poll_us) {
            return Err(t::IOERR_ABORTED as i8);
        }
        // Mark before START so panic recovery always drains if hardware can
        // have seen a descriptor.
        active.started = true;
        reg_write(REG_START, control);
        let acknowledged = wait_status(timer, 3, true, 200, active.poll_us);
        let completed = acknowledged && wait_status(timer, 2, true, 20_000, active.poll_us);
        let status = reg_read(REG_STATUS);
        if !completed {
            return Err(t::IOERR_ABORTED as i8);
        }
        if status & 15 == if control & 2 != 0 { 10 } else { 2 } {
            return Ok(());
        }
        if status & 23 != 22 {
            return Err(t::IOERR_ABORTED as i8);
        }
    }
    Err(t::IOERR_ABORTED as i8)
}
