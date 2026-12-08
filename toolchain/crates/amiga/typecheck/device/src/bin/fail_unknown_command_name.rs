//@ fail: expected a command number or CMD_RESET, CMD_READ, CMD_WRITE, CMD_UPDATE, or CMD_CLEAR
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0)]
mod device {
    #[command(CMD_SEEK)]
    pub fn seek() -> i8 { 0 }
}
