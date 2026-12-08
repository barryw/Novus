//@ fail: #[export] names 1 registers for 2 arguments
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "typecheck.library", version = 1, revision = 0)]
mod library {
    #[export(d0)]
    pub fn value(a: u32, b: u32) -> u32 { a + b }
}
