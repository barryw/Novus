//! utility.library: arithmetic, dates, and caseless comparison.

use crate::Check;
use amiga_sys::Utility;
use amiga_sys::types as t;

pub fn check() -> Check {
    let Ok(utility) = Utility::open(37) else {
        println!("skipped");
        return Ok(());
    };

    // 32-bit arithmetic against the compiler's.
    let signed = [0, 1, -1, 2, -2, 7, -7, 10, 1000, -1000, 65535, 65536, -65536, 0x1234_5678, i32::MAX, i32::MIN, i32::MIN + 1];
    for &a in &signed {
        for &b in &signed {
            if let Some(product) = a.checked_mul(b) {
                ensure!(utility.SMult32(a, b) == product);
            }
            match utility.SDivMod32(a, b) {
                Some(result) => ensure!(result == (a / b, a % b)),
                None => ensure!(b == 0 || (a == i32::MIN && b == -1)),
            }
        }
    }
    let unsigned = [0, 1, 2, 3, 7, 10, 1000, 65535, 65536, 0x1234_5678, 0x8000_0000, u32::MAX - 1, u32::MAX];
    for &a in &unsigned {
        for &b in &unsigned {
            if let Some(product) = a.checked_mul(b) {
                ensure!(utility.UMult32(a, b) == product);
            }
            match utility.UDivMod32(a, b) {
                Some(result) => ensure!(result == (a / b, a % b)),
                None => ensure!(b == 0),
            }
        }
    }

    if let Some(v39) = utility.v39() {
        // The Autodoc does not say which register holds which half of the
        // product: this is where the methods' reading of it is checked.
        for &a in &unsigned {
            for &b in &unsigned {
                ensure!(v39.UMult64(a, b) == a as u64 * b as u64);
                ensure!(v39.SMult64(a as i32, b as i32) == a as i32 as i64 * b as i32 as i64);
            }
        }
        let first = v39.GetUniqueID();
        ensure!(v39.GetUniqueID() != first);
    }

    if let Some(v47) = utility.v47() {
        // SAFETY: every library base starts with a Library node.
        let revision = unsafe { (*utility.as_raw().cast::<t::Library>()).lib_Revision };
        let current = utility.version() > 47 || revision >= 3;
        println!("ndk: utility: version {}.{revision}", utility.version());
        // Before 47.3 the vector table was laid out differently: nothing is called.
        ensure!(v47.UDivMod64(0, 6, 3) == current.then_some((2, 0)) && v47.SDivMod64(0, 6, 3) == current.then_some((2, 0)));
        let dividends = [0u64, 1, 7, 0xffff_ffff, 0x1_0000_0000, 0x1234_5678_9abc_def0, 0x7fff_ffff_ffff_ffff, 0x8000_0000_0000_0000, u64::MAX];
        for &dividend in &dividends {
            for &divisor in &unsigned {
                let (hi, lo) = ((dividend >> 32) as u32, dividend as u32);
                let expected = (divisor != 0 && dividend / (divisor as u64).max(1) <= u32::MAX as u64).then(|| ((dividend / divisor as u64) as u32, (dividend % divisor as u64) as u32));
                ensure!(v47.UDivMod64(hi, lo, divisor) == expected.filter(|_| current));
            }
            for &divisor in &signed {
                let (dividend, wide) = (dividend as i64, divisor as i64);
                let expected = dividend.checked_div(wide).and_then(|quotient| i32::try_from(quotient).ok()).map(|quotient| (quotient, (dividend % wide) as i32));
                ensure!(v47.SDivMod64((dividend >> 32) as i32, dividend as u32, divisor) == expected.filter(|_| current));
            }
        }
    }

    // Case conversion and caseless comparison; ASCII only, which no language changes.
    ensure!(utility.ToUpper(b'a') == b'A' && utility.ToUpper(b'Z') == b'Z' && utility.ToUpper(b'1') == b'1');
    ensure!(utility.ToLower(b'A') == b'a' && utility.ToLower(b'z') == b'z' && utility.ToLower(b'1') == b'1');
    for character in 0..=255u8 {
        let _ = (utility.ToUpper(character), utility.ToLower(character));
    }
    ensure!(utility.Stricmp(c"Hello", c"hELLO") == 0 && utility.Stricmp(c"", c"") == 0);
    ensure!(utility.Stricmp(c"apple", c"BANANA") < 0 && utility.Stricmp(c"BANANA", c"apple") > 0);
    ensure!(utility.Stricmp(c"abc", c"abcd") < 0 && utility.Stricmp(c"abcd", c"abc") > 0);
    ensure!(utility.Strnicmp(c"abcX", c"ABCy", 3) == 0 && utility.Strnicmp(c"abcX", c"ABCy", 4) < 0);
    ensure!(utility.Strnicmp(c"abc", c"ABC", u32::MAX) == 0 && utility.Strnicmp(c"abc", c"ABCD", u32::MAX) < 0);
    println!("ndk: utility: Strnicmp length 0 gives {}", utility.Strnicmp(c"a", c"b", 0));

    // Dates.
    let mut date = t::ClockData { sec: 9, min: 9, hour: 9, mday: 9, month: 9, year: 9, wday: 9 };
    utility.Amiga2Date(0, &mut date);
    ensure!((date.year, date.month, date.mday, date.hour, date.min, date.sec) == (1978, 1, 1, 0, 0, 0));
    ensure!(utility.CheckDate(&date) == Some(0));
    utility.Amiga2Date(86400 + 3600 + 60 + 1, &mut date);
    ensure!((date.year, date.month, date.mday, date.hour, date.min, date.sec) == (1978, 1, 2, 1, 1, 1));
    for seconds in [1, 59, 86399, 86400, 68_256_000, 694_224_000, 1_000_000_000, 1_500_000_000, 2_000_000_000] {
        utility.Amiga2Date(seconds, &mut date);
        ensure!(utility.CheckDate(&date) == Some(seconds));
        // SAFETY: Amiga2Date made the date, so it is legal.
        ensure!(unsafe { utility.Date2Amiga(&date) } == seconds);
    }
    // The end of the range: no result is promised, only a return.
    utility.Amiga2Date(u32::MAX, &mut date);
    let _ = utility.CheckDate(&date);
    let legal = t::ClockData { sec: 0, min: 0, hour: 12, mday: 29, month: 2, year: 1980, wday: 0 };
    ensure!(utility.CheckDate(&legal).is_some());
    ensure!(utility.CheckDate(&t::ClockData { wday: 0xffff, ..legal }) == utility.CheckDate(&legal));
    let illegal = [
        t::ClockData { year: 1981, ..legal },
        t::ClockData { year: 1977, ..legal },
        t::ClockData { month: 13, ..legal },
        t::ClockData { month: 0, ..legal },
        t::ClockData { mday: 0, ..legal },
        t::ClockData { mday: 30, ..legal },
        t::ClockData { hour: 24, ..legal },
        t::ClockData { min: 60, ..legal },
        t::ClockData { sec: 60, ..legal },
        t::ClockData { sec: 0xffff, min: 0xffff, hour: 0xffff, mday: 0xffff, month: 0xffff, year: 0xffff, wday: 0xffff },
        t::ClockData { sec: 0, min: 0, hour: 0, mday: 0, month: 0, year: 0, wday: 0 },
    ];
    for date in &illegal {
        ensure!(utility.CheckDate(date).is_none());
    }
    Ok(())
}
