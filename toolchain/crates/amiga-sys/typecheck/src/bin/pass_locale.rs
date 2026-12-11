//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

use amiga_sys::locale::{Catalog, OpenedLocale};

fn strings(locale: &amiga_sys::Locale) -> Option<usize> {
    let current: OpenedLocale<'_> = locale.OpenLocale(None)?;
    let named = locale.OpenLocale(c"ENVARC:Sys/locale.prefs");
    let sunday: &core::ffi::CStr = locale.GetLocaleStr(&current, t::DAY_1)?;
    // SAFETY: compile-only.
    let catalog: Option<Catalog<'_>> = unsafe { locale.OpenCatalogA(None, c"app.catalog", Some(c"english"), None, 0) };
    // SAFETY: compile-only.
    let other = unsafe { locale.OpenCatalogA(Some(&current), c"app.catalog", None, Some(c"deutsch"), 2) };
    let quit: &core::ffi::CStr = locale.GetCatalogStr(catalog.as_ref(), 1, c"Quit");
    let open: &core::ffi::CStr = locale.GetCatalogStr(None, 2, c"Open");
    let length = sunday.count_bytes() + quit.count_bytes() + open.count_bytes();
    if let Some(catalog) = catalog {
        let raw: NonNull<t::Catalog> = catalog.as_raw();
        locale.CloseCatalog(catalog);
    }
    drop(other);
    locale.CloseLocale(current);
    Some(length)
}

fn characters(locale: &amiga_sys::Locale, current: &OpenedLocale<'_>, character: u32) -> bool {
    let converted: u32 = locale.ConvToLower(current, locale.ConvToUpper(current, character));
    let order: core::cmp::Ordering = locale.StrnCmp(current, c"a", c"B", None, Collation::Collate2);
    let prefix = locale.StrnCmp(current, c"abc", c"abd", Some(2), Collation::Ascii).is_eq()
        && locale.StrnCmp(current, c"abc", c"abd", Some(usize::MAX), Collation::Collate1).is_lt();
    locale.IsAlNum(current, character) || locale.IsAlpha(current, character) || locale.IsCntrl(current, character)
        || locale.IsDigit(current, character) || locale.IsGraph(current, character) || locale.IsLower(current, character)
        || locale.IsPrint(current, character) || locale.IsPunct(current, character) || locale.IsSpace(current, character)
        || locale.IsUpper(current, character) || locale.IsXDigit(current, character) || prefix
}

fn raw(locale: &amiga_sys::Locale) {
    if let Some(current) = locale.OpenLocale(None) {
        // SAFETY: compile-only.
        let raw: NonNull<t::Locale> = unsafe { current.into_raw() };
        // SAFETY: compile-only.
        let Some(again) = (unsafe { OpenedLocale::from_raw(locale, raw) }) else { return };
        let mut date = t::DateStamp { ds_Days: 0, ds_Minute: 0, ds_Tick: 0 };
        // SAFETY: compile-only.
        let _: bool = unsafe { locale.ParseDate(again.as_raw(), &mut date, c"%d", None) };
    }
}

fn main() {
    let _ = (strings as fn(_) -> _, characters as fn(_, _, _) -> _, raw as fn(_));
}
