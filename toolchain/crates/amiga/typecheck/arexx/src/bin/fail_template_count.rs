//@ fail: template has 2 items for 1 arguments
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER")]
impl Counter {
    #[arexx(template = "A/N,B/N")]
    fn add(&mut self, a: Option<i32>) {}
}

fn main() {}
