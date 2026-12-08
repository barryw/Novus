//@ fail: unknown or repeated library option
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "typecheck.library", version = 1, revision = 0, shared)]
mod library {
    #[export]
    pub fn value() -> u32 { 42 }
}
