//@ fail: an ARexx command must be a safe, synchronous method
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER")]
impl Counter {
    async fn get(&self) {}
}

fn main() {}
