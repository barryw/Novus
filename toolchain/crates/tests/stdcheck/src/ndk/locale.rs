//! `locale.library`: the reviewed methods of `amiga_sys::Locale`.

use crate::Check;
use amiga_sys::locale::Collation;
use amiga_sys::types as t;
use std::cmp::Ordering;

pub fn check() -> Check {
    let Ok(locale) = amiga_sys::Locale::open(38) else {
        println!("skipped");
        return Ok(());
    };
    // No "please insert volume" requester while this check looks for files.
    // SAFETY: the caller is a process; the field is restored below.
    let process = unsafe { amiga_sys::exec::FindTask(amiga_sys::exec_base(), std::ptr::null()) }.cast::<t::Process>();
    // SAFETY: as above.
    let window = unsafe { std::ptr::replace(&raw mut (*process).pr_WindowPtr, usize::MAX as t::APTR) };
    let result = checks(&locale);
    // SAFETY: as above.
    unsafe { (*process).pr_WindowPtr = window };
    result
}

fn checks(locale: &amiga_sys::Locale) -> Check {
    let current = locale.OpenLocale(None).ok_or("no default locale")?;
    ensure!(locale.OpenLocale(c"RAM:novus-no-such-locale.prefs").is_none());

    // Standard strings: valid numbers give text, others nothing.
    let sunday = locale.GetLocaleStr(&current, t::DAY_1).ok_or("no name for DAY_1")?;
    ensure!(!sunday.is_empty());
    ensure!(locale.GetLocaleStr(&current, t::YESSTR).is_some());
    ensure!(locale.GetLocaleStr(&current, 100_000).is_none());
    ensure!(locale.GetLocaleStr(&current, u32::MAX).is_none());

    // Characters. ASCII is the same in every locale.
    let c = |character: u8| u32::from(character);
    ensure!(locale.ConvToUpper(&current, c(b'a')) == c(b'A') && locale.ConvToLower(&current, c(b'A')) == c(b'a'));
    ensure!(locale.ConvToUpper(&current, c(b'1')) == c(b'1') && locale.ConvToLower(&current, c(b'z')) == c(b'z'));
    ensure!(locale.IsAlpha(&current, c(b'a')) && !locale.IsAlpha(&current, c(b'1')));
    ensure!(locale.IsAlNum(&current, c(b'z')) && locale.IsAlNum(&current, c(b'5')) && !locale.IsAlNum(&current, c(b' ')));
    ensure!(locale.IsDigit(&current, c(b'7')) && !locale.IsDigit(&current, c(b'a')));
    ensure!(locale.IsXDigit(&current, c(b'f')) && !locale.IsXDigit(&current, c(b'g')));
    ensure!(locale.IsSpace(&current, c(b' ')) && !locale.IsSpace(&current, c(b'x')));
    ensure!(locale.IsUpper(&current, c(b'Q')) && !locale.IsUpper(&current, c(b'q')));
    ensure!(locale.IsLower(&current, c(b'q')) && !locale.IsLower(&current, c(b'Q')));
    ensure!(locale.IsPunct(&current, c(b'!')) && !locale.IsPunct(&current, c(b'a')));
    ensure!(locale.IsCntrl(&current, 7) && !locale.IsCntrl(&current, c(b'a')));
    ensure!(locale.IsGraph(&current, c(b'x')) && !locale.IsGraph(&current, 7));
    let _ = locale.IsPrint(&current, c(b' '));
    // Beyond one byte nothing is converted and nothing matches on any
    // version, whatever language driver is loaded: the library is not asked.
    for wide in [0x100, 0x1234_5678, u32::MAX] {
        ensure!(locale.ConvToUpper(&current, wide) == wide && locale.ConvToLower(&current, wide) == wide);
        ensure!(!locale.IsAlNum(&current, wide) && !locale.IsAlpha(&current, wide) && !locale.IsCntrl(&current, wide));
        ensure!(!locale.IsDigit(&current, wide) && !locale.IsGraph(&current, wide) && !locale.IsLower(&current, wide));
        ensure!(!locale.IsPrint(&current, wide) && !locale.IsPunct(&current, wide) && !locale.IsSpace(&current, wide));
        ensure!(!locale.IsUpper(&current, wide) && !locale.IsXDigit(&current, wide));
    }
    for character in 0..=255 {
        let _ = (locale.ConvToUpper(&current, character), locale.IsPrint(&current, character), locale.IsUpper(&current, character));
    }

    // Comparison, with every length a caller can pass.
    for collation in [Collation::Ascii, Collation::Collate1, Collation::Collate2] {
        ensure!(locale.StrnCmp(&current, c"abc", c"abc", None, collation) == Ordering::Equal);
        ensure!(locale.StrnCmp(&current, c"abc", c"abd", None, collation) == Ordering::Less);
        ensure!(locale.StrnCmp(&current, c"abd", c"abc", None, collation) == Ordering::Greater);
        ensure!(locale.StrnCmp(&current, c"abc", c"abd", Some(2), collation) == Ordering::Equal);
        ensure!(locale.StrnCmp(&current, c"abc", c"abd", Some(3), collation) == Ordering::Less);
        ensure!(locale.StrnCmp(&current, c"abc", c"abd", Some(0), collation) == Ordering::Equal);
        ensure!(locale.StrnCmp(&current, c"abc", c"abcd", Some(usize::MAX), collation) == Ordering::Less);
        ensure!(locale.StrnCmp(&current, c"abc", c"ab", Some(1000), collation) == Ordering::Greater);
        ensure!(locale.StrnCmp(&current, c"", c"", Some(5), collation) == Ordering::Equal);
        ensure!(locale.StrnCmp(&current, c"", c"a", None, collation) == Ordering::Less);
    }
    ensure!(locale.StrnCmp(&current, c"ABC", c"abc", None, Collation::Ascii) == Ordering::Equal);

    // Catalogs. Without one the program's own strings come back.
    // SAFETY (every OpenCatalogA below): the one catalog that can be found
    // is the one AmigaOS 3.2 installs, which is well formed.
    ensure!(locale.GetCatalogStr(None, 5, c"built in") == c"built in");
    let missing = unsafe { locale.OpenCatalogA(None, c"novus-no-such.catalog", Some(c"english"), None, 0) };
    ensure!(missing.is_none());
    ensure!(unsafe { locale.OpenCatalogA(Some(&current), c"novus-no-such.catalog", None, Some(c"deutsch"), 3) }.is_none());
    // One that AmigaOS 3.2 installs; absent elsewhere, which is not a fault.
    // Its strings are numbered by display mode: 0x11000 is NTSC low resolution.
    let (name, language) = (c"Sys/monitors.catalog", c"english");
    match unsafe { locale.OpenCatalogA(Some(&current), name, None, Some(language), 0) } {
        Some(catalog) => {
            println!("ndk: locale: catalog opened");
            let text = locale.GetCatalogStr(Some(&catalog), 0x11000, c"built in");
            ensure!(text == c"NTSC:Low Res");
            ensure!(locale.GetCatalogStr(Some(&catalog), 0, c"built in") == c"built in");
            ensure!(locale.GetCatalogStr(Some(&catalog), i32::MAX, c"built in") == c"built in");
            ensure!(locale.GetCatalogStr(Some(&catalog), i32::MIN, c"built in") == c"built in");
            // A second opening shares the catalog; a version that is not its own is refused.
            let second = unsafe { locale.OpenCatalogA(None, name, None, Some(language), 0) }.ok_or("catalog did not open twice")?;
            ensure!(locale.GetCatalogStr(Some(&second), 0x11000, c"built in") == text);
            ensure!(unsafe { locale.OpenCatalogA(Some(&current), name, None, Some(language), 65535) }.is_none());
            drop(second);
            ensure!(text == c"NTSC:Low Res");
            locale.CloseCatalog(catalog);
        }
        None => println!("ndk: locale: no catalog to open"),
    }

    // Guards release: opening and closing does not use memory up.
    ensure!(sunday == locale.GetLocaleStr(&current, t::DAY_1).ok_or("no name for DAY_1")?);
    // SAFETY: AvailMem only reads the free lists.
    let free = || unsafe { amiga_sys::exec::AvailMem(amiga_sys::exec_base(), t::MEMF_ANY) };
    let before = free();
    for _ in 0..500 {
        let again = locale.OpenLocale(None).ok_or("no default locale")?;
        ensure!(locale.GetLocaleStr(&again, t::DAY_1).is_some());
        drop(unsafe { locale.OpenCatalogA(Some(&again), name, None, Some(language), 0) });
        locale.CloseLocale(again);
    }
    ensure!(free() + 16 * 1024 > before);

    // Locales and catalogs forgotten are closed when the handle they came from is dropped.
    let second = amiga_sys::Locale::open(38).map_err(|error| error.to_string())?;
    super::exit::forgotten("locales", second, 100, |locale| locale.OpenLocale(None).map(std::mem::forget).is_some())?;
    if unsafe { locale.OpenCatalogA(None, name, None, Some(language), 0) }.is_some() {
        let second = amiga_sys::Locale::open(38).map_err(|error| error.to_string())?;
        super::exit::forgotten("catalogs", second, 100, |locale| unsafe { locale.OpenCatalogA(None, name, None, Some(language), 0) }.map(std::mem::forget).is_some())?;
    }
    locale.CloseLocale(current);
    Ok(())
}
