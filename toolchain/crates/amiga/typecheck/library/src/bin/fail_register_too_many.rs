//@ fail: an export takes at most 14 register arguments (d0-d7, a0-a5)
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "typecheck.library", version = 1, revision = 0)]
mod library {
    #[export(d0, d1, d2, d3, d4, d5, d6, d7, a0, a1, a2, a3, a4, a5, a5)]
    pub fn value(a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8, h: u8, i: u8, j: u8, k: u8, l: u8, m: u8, n: u8, o: u8) {}
}
