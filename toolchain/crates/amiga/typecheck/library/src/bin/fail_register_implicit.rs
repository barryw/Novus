//@ fail: 9 arguments need registers named, as in #[export(d0, d1, a0)]
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "typecheck.library", version = 1, revision = 0)]
mod library {
    #[export]
    pub fn value(a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8, h: u8, i: u8) -> u8 { a + b + c + d + e + f + g + h + i }
}
