//@ fail: published `Second` at LVO -36 was removed: published functions keep their slot; to retire one, keep it as a stub marked #[export(private)]
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "lockremoved.library", version = 1, revision = 0)]
mod library {
    #[export]
    pub fn first(value: i32) -> i32 { value }
}
