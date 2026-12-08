//@ pass
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0, unit = Disk, units = 4, exclusive, device_type = 14, stack = 8192)]
mod device {
    use amiga::device::prelude::*;

    #[derive(Default)]
    pub struct Disk { bytes: [u8; 32], writes: u32 }

    #[command(CMD_READ)]
    pub fn read(disk: &mut Disk, offset: u32, data: &mut [u8]) -> Result<u32, i8> {
        let bytes = disk.bytes.get(offset as usize..).and_then(|rest| rest.get(..data.len()));
        data.copy_from_slice(bytes.ok_or(IOERR_BADLENGTH)?);
        Ok(data.len() as u32)
    }

    #[command(CMD_WRITE)]
    pub fn write(disk: &mut Disk, offset: u32, data: &[u8]) -> Result<u32, i8> {
        let bytes = disk.bytes.get_mut(offset as usize..).and_then(|rest| rest.get_mut(..data.len()));
        bytes.ok_or(IOERR_BADLENGTH)?.copy_from_slice(data);
        disk.writes += 1;
        Ok(data.len() as u32)
    }

    #[command(CMD_UPDATE)]
    pub fn update() -> i8 { 0 }

    #[command(CMD_CLEAR)]
    pub fn clear(disk: &mut Disk) -> Result<(), i8> { disk.bytes = [0; 32]; Ok(()) }

    #[command(20, quick)]
    pub fn writes(disk: &Disk) -> Result<u32, i8> { Ok(disk.writes) }

    #[command(21)]
    pub fn seek(_disk: &mut Disk, offset: u32) -> i8 { if offset < 32 { 0 } else { IOERR_BADADDRESS } }

    #[command(22)]
    pub fn send(data: &[u8]) -> Result<u32, i8> { Ok(data.len() as u32) }
}
