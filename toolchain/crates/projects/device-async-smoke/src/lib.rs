#![no_std]
#![forbid(unsafe_code)]

use amiga::device::prelude::*;

// Two units of 256 bytes each, served by unit tasks: CMD_READ, CMD_WRITE,
// CMD_UPDATE, and CMD_CLEAR, plus a quick size query.
#[amiga_device(name = "device-async-smoke.device", version = 1, revision = 0, unit = Store, units = 2, device_type = 14)]
mod store {
    use amiga::device::prelude::*;

    /// One unit's bytes and its write count.
    pub struct Store {
        bytes: [u8; 256],
        writes: u32,
    }

    impl Default for Store {
        fn default() -> Self {
            Self { bytes: [0; 256], writes: 0 }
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
}
