//@ pass
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "typecheck.library", version = 1, revision = 0, per_opener = State)]
mod library {
    #[derive(Default)]
    pub struct State { total: i32 }

    #[export(d0)]
    pub fn add(state: &mut State, value: i32) -> i32 { state.total += value; state.total }

    #[export]
    pub fn total(state: &State) -> i32 { state.total }

    #[export(d1)]
    pub fn shared(value: u8) -> u8 { value }
}
