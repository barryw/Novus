//@ fail: unknown or repeated device option
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0, exclusive, exclusive)]
mod device {
    #[command(CMD_RESET, quick)]
    pub fn reset() -> i8 { 0 }
}
