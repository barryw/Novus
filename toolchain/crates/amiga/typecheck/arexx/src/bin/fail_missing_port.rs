//@ fail: missing `port = "NAME"`
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host()]
impl Counter {
    fn get(&self) {}
}

fn main() {}
