//@ fail: ARexx port name must be 1 to 24 upper-case letters
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER.1")]
impl Counter {
    fn get(&self) {}
}

fn main() {}
