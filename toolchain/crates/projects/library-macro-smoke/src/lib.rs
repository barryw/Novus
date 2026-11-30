#![no_std]
#![forbid(unsafe_code)]

use amiga::library::prelude::*;

#[amiga_library(name = "library-macro-smoke.library", version = 1, revision = 0)]
mod mathutils {
    #[export]
    pub fn add(a: i32, b: i32) -> i32 { a + b }

    #[export]
    pub fn multiply(a: i32, b: i32) -> i32 { a * b }
}
