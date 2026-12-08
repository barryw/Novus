//@ fail: an ARexx command cannot return `f32`
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER")]
impl Counter {
    fn ratio(&self) -> f32 { 0.5 }
}

fn main() {}
