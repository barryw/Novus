//@ fail: an ARexx command takes `&mut self` or `&self`
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER")]
impl Counter {
    fn get(value: i32) {}
}

fn main() {}
