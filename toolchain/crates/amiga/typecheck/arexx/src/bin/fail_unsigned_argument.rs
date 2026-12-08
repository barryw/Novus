//@ fail: unsupported ARexx argument type
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER")]
impl Counter {
    fn add(&mut self, amount: u32) {}
}

fn main() {}
