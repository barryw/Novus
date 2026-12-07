//@ fail: `name` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn check(locale: &amiga_sys::Locale) {
    let catalog;
    {
        let name = std::ffi::CString::new("app.catalog").unwrap();
        // SAFETY: compile-only.
        catalog = unsafe { locale.OpenCatalogA(None, &name, None, None, 0) };
    }
    drop(catalog);
}
fn main() {}
