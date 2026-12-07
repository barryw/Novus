//@ fail: borrowed value does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::amigaguide::NewAmigaGuide;
fn check(amigaguide: &Amigaguide, guide: &amiga_sys::amigaguide::AmigaGuide<'_>) {
    let command = *b"LINK MAIN\0";
    let command = core::ffi::CStr::from_bytes_with_nul(&command).unwrap();
    let _ = amigaguide.SendAmigaGuideCmdA(guide, command);
}
fn main() {}
