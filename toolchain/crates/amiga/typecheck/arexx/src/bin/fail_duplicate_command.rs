//@ fail: duplicate ARexx command `GET`
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER")]
impl Counter {
    fn get(&self) {}
    #[arexx(name = "get")]
    fn fetch(&self) {}
}

fn main() {}
