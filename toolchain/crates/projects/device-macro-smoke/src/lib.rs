#![no_std]
#![forbid(unsafe_code)]

use amiga::device::prelude::*;

#[amiga_device(name = "device-macro-smoke.device", version = 1, revision = 0, exclusive)]
mod device {
    #[command(CMD_RESET, quick)]
    pub fn reset() -> i8 { 0 }
}
