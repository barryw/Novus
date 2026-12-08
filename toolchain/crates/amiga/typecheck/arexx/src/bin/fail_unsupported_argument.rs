//@ fail: unsupported ARexx argument type
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER")]
impl Counter {
    fn scale(&mut self, factor: f32) {}
}

fn main() {}
