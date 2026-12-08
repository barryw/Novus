//@ fail: an ARexx host needs at least one command method
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER")]
impl Counter {
}

fn main() {}
