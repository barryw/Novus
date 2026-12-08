//@ fail: command takes unit state, but the device has no `unit = Type`
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0)]
mod device {
    pub struct Disk;

    #[command(20)]
    pub fn size(_disk: &Disk) -> i8 { 0 }
}
