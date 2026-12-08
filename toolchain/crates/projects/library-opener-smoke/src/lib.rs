#![no_std]
#![forbid(unsafe_code)]

use amiga::library::prelude::*;

// Per-opener state, register arguments, a void export, and a retired slot.
// library-opener-smoke.lvo locks the published LVOs.
#[amiga_library(name = "library-opener-smoke.library", version = 1, revision = 0, per_opener = Tally)]
mod tally {
    /// One opener's running total.
    #[derive(Default)]
    pub struct Tally {
        total: i32,
        calls: u16,
    }

    /// LVO -30: adds `value` to this opener's total and returns the total.
    #[export(d0)]
    pub fn add(tally: &mut Tally, value: i32) -> i32 {
        tally.total = tally.total.wrapping_add(value);
        tally.calls = tally.calls.wrapping_add(1);
        tally.total
    }

    /// LVO -36: number of `add` calls by this opener.
    #[export]
    pub fn calls(tally: &Tally) -> u16 {
        tally.calls
    }

    /// LVO -42: arguments in address and preserved registers.
    #[export(a0, d2, a3)]
    pub fn mix(a: u32, b: i16, c: u8) -> i32 {
        (a as i32).wrapping_sub(i32::from(b) * i32::from(c))
    }

    /// LVO -48: a retired slot keeps its place and returns an error.
    #[export(private)]
    pub fn retired() -> i32 {
        -1
    }

    /// LVO -54: clears this opener's total.
    #[export]
    pub fn clear(tally: &mut Tally) {
        tally.total = 0;
    }
}
