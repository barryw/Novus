//@ fail: command must return i8, Result<u32, i8>, or Result<(), i8>
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0)]
mod device {
    #[command(20)]
    pub fn size() -> u32 { 0 }
}
