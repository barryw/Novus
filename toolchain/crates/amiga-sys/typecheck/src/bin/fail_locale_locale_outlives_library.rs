//@ fail: `locale` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check() {
    let current;
    {
        let locale = amiga_sys::Locale::open(38).unwrap();
        current = locale.OpenLocale(None);
    }
    drop(current);
}
fn main() {}
