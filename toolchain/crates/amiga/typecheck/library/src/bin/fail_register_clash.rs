//@ fail: register `d1` is used twice
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "typecheck.library", version = 1, revision = 0)]
mod library {
    #[export(d1, d1)]
    pub fn value(a: u32, b: u32) -> u32 { a + b }
}
