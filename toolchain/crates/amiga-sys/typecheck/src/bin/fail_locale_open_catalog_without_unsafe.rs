//@ fail: is unsafe and requires unsafe block
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(locale: &amiga_sys::Locale) {
    let _catalog = locale.OpenCatalogA(None, c"app.catalog", Some(c"english"), None, 0);
}
fn main() {}
