//@ fail: version must be at least 1
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "typecheck.library", version = 0, revision = 0)]
mod library {
    #[export]
    pub fn value() -> u32 { 42 }
}
