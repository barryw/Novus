//@ fail: lockmalformed.lvo line 3 is not `LVO RESULT Name(TYPES)(REGISTERS)` in LVO order; restore it from version control
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "lockmalformed.library", version = 1, revision = 0)]
mod library {
    #[export]
    pub fn first(value: i32) -> i32 { value }

    #[export]
    pub fn second(value: i32) -> i32 { value }
}
