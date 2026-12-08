//@ fail: CMD_STOP is handled by the device runtime
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0)]
mod device {
    #[command(CMD_STOP)]
    pub fn stop() -> i8 { 0 }
}
