//@ fail: NSCMD_DEVICEQUERY is handled by the device runtime
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0)]
mod device {
    #[command(0x4000)]
    pub fn query() -> i8 { 0 }
}
