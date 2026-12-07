//@ fail: borrow of moved value: `guide`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::amigaguide::NewAmigaGuide;
fn check(amigaguide: &Amigaguide) {
    let guide = amigaguide.OpenAmigaGuideAsyncA(&NewAmigaGuide { name: c"RAM:x", pub_screen: None, context: &[] }).unwrap();
    amigaguide.CloseAmigaGuide(guide);
    let _ = amigaguide.SendAmigaGuideCmdA(&guide, c"QUIT");
}
fn main() {}
