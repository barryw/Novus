//@ fail: stack must be 1024 to 1048576 bytes
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0, stack = 512)]
mod device {
    #[command(CMD_RESET, quick)]
    pub fn reset() -> i8 { 0 }
}
