//@ fail: `sp` is the stack pointer; use d0-d7 or a0-a5
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "typecheck.library", version = 1, revision = 0)]
mod library {
    #[export(sp)]
    pub fn value(a: u32) -> u32 { a }
}
