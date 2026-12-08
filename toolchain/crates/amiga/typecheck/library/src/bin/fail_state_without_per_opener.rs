//@ fail: export takes opener state, but the library has no `per_opener = Type`
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "typecheck.library", version = 1, revision = 0)]
mod library {
    pub struct State;

    #[export]
    pub fn total(_state: &State) -> i32 { 0 }
}
