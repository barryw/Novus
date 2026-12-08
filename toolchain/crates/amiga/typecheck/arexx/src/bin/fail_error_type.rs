//@ fail: an ARexx command cannot return
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER")]
impl Counter {
    fn get(&self) -> Result<i32, String> { Ok(1) }
}

fn main() {}
