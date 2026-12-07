//@ fail: cannot move out of `catalog` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(locale: &amiga_sys::Locale) {
    // SAFETY: compile-only.
    let catalog = unsafe { locale.OpenCatalogA(None, c"app.catalog", Some(c"english"), None, 0) }.unwrap();
    let quit = locale.GetCatalogStr(Some(&catalog), 1, c"Quit");
    locale.CloseCatalog(catalog);
    let _ = quit.count_bytes();
}
fn main() {}
