//@ fail: export ABI supports i8, u8, i16, u16, i32, or u32
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "typecheck.library", version = 1, revision = 0)]
mod library {
    #[export]
    pub fn value(a: u64) -> u32 { a as u32 }
}
