#![no_std]
#![forbid(unsafe_code)]

use amiga::device::prelude::*;

// Two units of 256 bytes each, served by unit tasks: CMD_READ, CMD_WRITE,
// CMD_UPDATE, and CMD_CLEAR, plus a quick size query, and test commands
// that hold a unit task or panic.
#[amiga_device(name = "device-async-smoke.device", version = 1, revision = 0, unit = Store, units = 4, device_type = 14)]
mod store {
    use amiga::device::prelude::*;
    use core::sync::atomic::{AtomicBool, Ordering};

    use amiga::device::{MiggySdBus, MiggySdBusError, Request};

    /// Set by command 25 to end a command 22.
    static RELEASED: AtomicBool = AtomicBool::new(false);

    /// One unit's bytes and its write count.
    #[repr(align(32))]
    pub struct Store {
        bytes: [u8; 256],
        writes: u32,
        bus: Option<MiggySdBus>,
    }

    // Unit 2 models removable hardware controlled by command 26.
    static PRESENT: AtomicBool = AtomicBool::new(false);

    #[on_open]
    pub fn open(number: u32) -> Option<Store> {
        if number == 3 { panic!("constructor panic"); }
        if number == 2 && !PRESENT.load(Ordering::Relaxed) { return None; }
        Some(Store { bus: None, bytes: [0; 256], writes: if number == 2 { number } else { 0 } })
    }

    #[command(26, quick)]
    pub fn set_present(value: u32) -> i8 {
        PRESENT.store(value != 0, Ordering::Relaxed);
        0
    }

    #[command(27)]
    pub fn claim(store: &mut Store, request: &mut Request) -> Result<u32, i8> {
        if store.bus.is_none() {
            store.bus = Some(MiggySdBus::open().map_err(|_| IOERR_OPENFAIL)?);
        }
        request.with_sd_bus(store.bus.as_ref().ok_or(IOERR_OPENFAIL)?, || 27)
            .map_err(|_| IOERR_ABORTED)
    }

    #[command(28, quick)]
    pub fn inline_claim(store: &Store, request: &mut Request) -> Result<u32, i8> {
        match request.with_sd_bus(store.bus.as_ref().ok_or(IOERR_OPENFAIL)?, || ()) {
            Err(MiggySdBusError::WrongContext) => Ok(28),
            _ => Err(IOERR_SELFTEST),
        }
    }

    fn range(offset: u32, length: usize) -> Result<core::ops::Range<usize>, i8> {
        let start = offset as usize;
        match start.checked_add(length) {
            Some(end) if end <= 256 => Ok(start..end),
            _ => Err(IOERR_BADLENGTH),
        }
    }

    #[command(CMD_READ)]
    pub fn read(store: &mut Store, offset: u32, data: &mut [u8]) -> Result<u32, i8> {
        data.copy_from_slice(&store.bytes[range(offset, data.len())?]);
        Ok(data.len() as u32)
    }

    #[command(CMD_WRITE)]
    pub fn write(store: &mut Store, offset: u32, data: &[u8]) -> Result<u32, i8> {
        store.bytes[range(offset, data.len())?].copy_from_slice(data);
        store.writes += 1;
        Ok(data.len() as u32)
    }

    #[command(CMD_UPDATE)]
    pub fn update() -> i8 {
        0
    }

    #[command(CMD_CLEAR)]
    pub fn clear(store: &mut Store) -> Result<(), i8> {
        store.bytes = [0; 256];
        Ok(())
    }

    /// Command 20: unit size in io_Actual; quick, so it may run in BeginIO.
    #[command(20, quick)]
    pub fn size(_store: &Store) -> Result<u32, i8> {
        Ok(256)
    }

    /// Command 21: number of completed writes in io_Actual.
    #[command(21)]
    pub fn writes(store: &Store) -> Result<u32, i8> {
        Ok(store.writes)
    }

    /// Command 22: keeps the unit task busy until command 25 releases it,
    /// so a test can close the unit while a handler runs. Gives up with
    /// error 1 after io_Offset rounds; io_Actual is the rounds it waited.
    #[command(22)]
    pub fn hold(rounds: u32) -> Result<u32, i8> {
        let mut waited = 0;
        while !RELEASED.load(Ordering::Acquire) {
            if waited == rounds {
                return Err(1);
            }
            waited += 1;
        }
        RELEASED.store(false, Ordering::Relaxed);
        Ok(waited)
    }

    /// Command 23: panics on the unit task.
    #[command(23)]
    pub fn fail(store: &Store, request: &mut Request) -> Result<(), i8> {
        request.with_sd_bus(store.bus.as_ref().ok_or(IOERR_OPENFAIL)?, || {
            panic!("device-async-smoke command 23 while holding SD semaphore")
        }).map_err(|_| IOERR_SELFTEST)
    }

    /// Command 24: panics inside BeginIO, on the caller's task.
    #[command(24, quick)]
    pub fn fail_quick() -> i8 {
        panic!("device-async-smoke command 24")
    }

    /// Command 25: releases command 22.
    #[command(25, quick)]
    pub fn release() -> i8 {
        RELEASED.store(true, Ordering::Release);
        0
    }
}
