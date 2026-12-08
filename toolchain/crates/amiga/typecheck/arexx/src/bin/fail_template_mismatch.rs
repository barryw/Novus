//@ fail: template item `COUNT` does not fit argument `count`
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER")]
impl Counter {
    #[arexx(template = "COUNT/A")]
    fn add(&mut self, count: i32) {}
}

fn main() {}
