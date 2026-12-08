//@ fail: command must be a public, safe, synchronous Rust function without generics
#![no_std]
#![no_main]
use amiga::device::prelude::*;

#[amiga_device(name = "typecheck.device", version = 1, revision = 0)]
mod device {
    #[command(20)]
    pub unsafe fn size() -> i8 { 0 }
}
