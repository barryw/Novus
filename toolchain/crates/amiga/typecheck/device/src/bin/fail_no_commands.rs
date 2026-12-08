//@ fail: device must have at least one #[command(N)] function
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0)]
mod device {
    pub fn helper() {}
}
