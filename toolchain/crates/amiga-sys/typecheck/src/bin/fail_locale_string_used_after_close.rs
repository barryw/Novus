//@ fail: cannot move out of `current` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(locale: &amiga_sys::Locale) {
    let current = locale.OpenLocale(None).unwrap();
    let sunday = locale.GetLocaleStr(&current, t::DAY_1);
    locale.CloseLocale(current);
    let _ = sunday.map(core::ffi::CStr::count_bytes);
}
fn main() {}
