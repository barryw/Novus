//@ fail: unknown or repeated device option; expected unit = Type, units = N, exclusive, device_type = N, or stack = N
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0, shared)]
mod device {
    #[command(CMD_RESET, quick)]
    pub fn reset() -> i8 { 0 }
}
