//@ fail: modifiers are /A /K /S /N /M /F, each once
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER")]
impl Counter {
    #[arexx(template = "QUIET/Q")]
    fn add(&mut self, quiet: bool) {}
}

fn main() {}
