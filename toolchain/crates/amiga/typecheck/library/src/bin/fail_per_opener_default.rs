//@ fail: the trait `Default` is not implemented for `State`
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "typecheck.library", version = 1, revision = 0, per_opener = State)]
mod library {
    pub struct State { total: i32 }

    #[export]
    pub fn total(state: &State) -> i32 { state.total }
}
