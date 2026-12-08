//@ fail: `First` at LVO -30 changed from `LONG First(LONG)(d0)` to `LONG First(LONG)(d1)`
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "lockchanged.library", version = 1, revision = 0)]
mod library {
    #[export(d1)]
    pub fn first(value: i32) -> i32 { value }
}
