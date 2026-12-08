//@ fail: the trait `Default` is not implemented for `device::Disk`
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0, unit = Disk)]
mod device {
    pub struct Disk;

    #[command(20)]
    pub fn size(_disk: &Disk) -> i8 { 0 }
}
