//@ fail: port must be a string
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = 5)]
impl Counter {
    fn get(&self) {}
}

fn main() {}
