//@ fail: is unsafe and requires unsafe block
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::amigaguide::NewAmigaGuide;
fn check(amigaguide: &Amigaguide) {
    let guide = amigaguide.OpenAmigaGuideAsyncA(&NewAmigaGuide { name: c"RAM:x", pub_screen: None, context: &[] }).unwrap();
    let key = amigaguide.LockAmigaGuideBase(guide.as_raw().as_ptr());
}
fn main() {}
