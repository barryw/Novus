//@ fail: duplicate device command number
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0)]
mod device {
    #[command(1)]
    pub fn first() -> i8 { 0 }

    #[command(CMD_RESET)]
    pub fn second() -> i8 { 0 }
}
