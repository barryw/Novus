#![no_std]
#![forbid(unsafe_code)]

use amiga::library::prelude::*;

#[amiga_library(name = "library-stub.library", version = 1, revision = 0)]
mod library {
    #[export]
    pub fn value() -> u32 { 42 }

    // Add more public safe functions with #[export]. Declaration order fixes
    // LVO order, so append new exports after published ones.
    // #[export]
    // pub fn add(left: i32, right: i32) -> i32 { left + right }
}

// Full control: replace the module above with `LibraryHooks` and
// `amiga_core::export_library!(Hooks);`. Remove forbid(unsafe_code), add
// amiga-core (`default-features = false, features = ["resident"]`) and amiga-sys
// dependencies in place of amiga,
// and keep only one definition.
// Implement any hooks needed; defaults handle omitted hooks.
/*
struct Hooks;
impl amiga_core::resident::LibraryHooks for Hooks {
    fn initialize(_base: *mut amiga_core::resident::LibraryContext) -> bool { true }
    fn open(_base: *mut amiga_core::resident::LibraryContext) -> bool { true }
    fn close(_base: *mut amiga_core::resident::LibraryContext) {}
    fn expunge(_base: *mut amiga_core::resident::LibraryContext) {}
    fn value(_base: *mut amiga_core::resident::LibraryContext) -> u32 { 42 }
}
amiga_core::export_library!(Hooks);
*/
