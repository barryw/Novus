//@ fail: command 0 is CMD_INVALID
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0)]
mod device {
    #[command(0)]
    pub fn invalid() -> i8 { 0 }
}
