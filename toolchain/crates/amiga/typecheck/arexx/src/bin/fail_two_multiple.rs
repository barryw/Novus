//@ fail: an ARexx command takes at most one Vec<String> or &[String]
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER")]
impl Counter {
    fn copy(&self, from: Vec<String>, to: Vec<String>) {}
}

fn main() {}
