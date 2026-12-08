//@ pass
#![no_std]
#![no_main]
use amiga::library::prelude::*;

#[amiga_library(name = "typecheck.library", version = 1, revision = 0)]
mod library {
    #[export(d0, a0)]
    pub fn mix(a: u32, b: i16) -> i32 { a as i32 + i32::from(b) }

    #[export(a5, d7, d2, a1)]
    pub fn four(a: u8, b: i8, c: u16, d: u32) -> u16 { u16::from(a) + b as u16 + c + d as u16 }

    #[export]
    pub fn implicit(a: i32, b: i32, c: i32) -> i32 { a + b + c }

    #[export(private)]
    pub fn retired() -> i32 { -1 }

    #[export]
    pub fn nothing() {}
}
