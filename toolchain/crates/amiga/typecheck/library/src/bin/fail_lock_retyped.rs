//@ fail: `First` at LVO -30 changed from `LONG First(LONG)(d0)` to `LONG First(ULONG)(d0)`: a published function keeps its arguments, registers, and result; add the new form as a new function at the end
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "lockchanged.library", version = 1, revision = 0)]
mod library {
    #[export]
    pub fn first(value: u32) -> i32 { value as i32 }
}
