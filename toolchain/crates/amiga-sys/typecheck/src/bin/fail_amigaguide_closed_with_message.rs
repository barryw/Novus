//@ fail: cannot move out of `guide` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::amigaguide::NewAmigaGuide;
fn check(amigaguide: &Amigaguide) {
    let guide = amigaguide.OpenAmigaGuideAsyncA(&NewAmigaGuide { name: c"RAM:x", pub_screen: None, context: &[] }).unwrap();
    let message = amigaguide.GetAmigaGuideMsg(&guide);
    amigaguide.CloseAmigaGuide(guide);
    drop(message);
}
fn main() {}
