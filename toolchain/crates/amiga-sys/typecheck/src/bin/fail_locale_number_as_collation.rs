//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(locale: &amiga_sys::Locale, current: &amiga_sys::locale::OpenedLocale<'_>) {
    let _ = locale.StrnCmp(current, c"a", c"b", None, t::SC_ASCII);
}
fn main() {}
