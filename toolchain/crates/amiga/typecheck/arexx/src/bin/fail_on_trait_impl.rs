//@ fail: #[arexx_host] goes on an `impl Type` block
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER")]
impl Default for Counter {
    fn default() -> Self { Counter { value: 0 } }
}

fn main() {}
