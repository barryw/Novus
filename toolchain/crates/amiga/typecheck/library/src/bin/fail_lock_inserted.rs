//@ fail: `Extra` was inserted at LVO -36, before published `Second`: published functions keep their slot; add new functions at the end
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "lockinserted.library", version = 1, revision = 0)]
mod library {
    #[export]
    pub fn first(value: i32) -> i32 { value }

    #[export]
    pub fn extra(value: i32) -> i32 { value }

    #[export]
    pub fn second(value: i32) -> i32 { value }
}
