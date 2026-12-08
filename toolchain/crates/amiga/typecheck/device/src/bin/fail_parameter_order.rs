//@ fail: command parameters are (unit: &mut Unit, offset: u32, data: &[u8] or &mut [u8]), each optional, in that order
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0)]
mod device {
    #[command(CMD_READ)]
    pub fn read(data: &mut [u8], offset: u32) -> i8 { data[0] = offset as u8; 0 }
}
