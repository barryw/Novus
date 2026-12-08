//@ pass
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "lockretire.library", version = 1, revision = 0)]
mod library {
    #[export(d0, private)]
    pub fn first(_value: i32) -> i32 { -1 }

    #[export]
    pub fn second(value: i32) -> i32 { value }
}
