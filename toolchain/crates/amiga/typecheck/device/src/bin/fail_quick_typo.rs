//@ fail: expected `quick`
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0)]
mod device {
    #[command(20, fast)]
    pub fn size() -> i8 { 0 }
}
