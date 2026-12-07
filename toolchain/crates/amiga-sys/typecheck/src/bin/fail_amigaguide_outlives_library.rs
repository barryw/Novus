//@ fail: `amigaguide` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::amigaguide::NewAmigaGuide;
fn check() {
    let guide;
    {
        let amigaguide = Amigaguide::open(40).unwrap();
        guide = amigaguide.OpenAmigaGuideAsyncA(&NewAmigaGuide { name: c"RAM:x", pub_screen: None, context: &[] });
    }
    drop(guide);
}
fn main() {}
