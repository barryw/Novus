//! `datebrowser.gadget`: calendar arithmetic.

use super::reaction::load;
use crate::Check;
use amiga_sys::Datebrowser;

pub fn check() -> Check {
    let Some(_loaded) = load(c"gadgets/datebrowser.gadget") else { return Ok(()) };
    let datebrowser = Datebrowser::open(0).map_err(|error| error.to_string())?;
    ensure!(datebrowser.JulianLeapYear(2024) && !datebrowser.JulianLeapYear(2023));
    ensure!(datebrowser.JulianMonthDays(2, 2024) == Some(29) && datebrowser.JulianMonthDays(2, 2023) == Some(28));
    ensure!(datebrowser.JulianMonthDays(1, 2023) == Some(31) && datebrowser.JulianMonthDays(12, 2023) == Some(31));
    ensure!(datebrowser.JulianMonthDays(4, 2023) == Some(30));
    ensure!(datebrowser.JulianMonthDays(0, 2023).is_none() && datebrowser.JulianMonthDays(13, 2023).is_none());
    ensure!(datebrowser.JulianMonthDays(!0, 2023).is_none());
    // Outside the documented ranges the vector is not called.
    ensure!(datebrowser.JulianWeekDay(0, 1, 2023).is_none() && datebrowser.JulianWeekDay(32, 1, 2023).is_none());
    ensure!(datebrowser.JulianWeekDay(1, 0, 2023).is_none() && datebrowser.JulianWeekDay(1, 13, 2023).is_none());
    // Monday 7 December 2026 and Saturday 1 January 2000.
    ensure!(datebrowser.JulianWeekDay(7, 12, 2026) == Some(1) && datebrowser.JulianWeekDay(1, 1, 2000) == Some(6));
    // 0 is Sunday to 6 Saturday, and the next day is the next weekday.
    for month in 1..=12 {
        let days = datebrowser.JulianMonthDays(month, 2026).ok_or("JulianMonthDays failed")?;
        ensure!((28..=31).contains(&days));
        let first = datebrowser.JulianWeekDay(1, month, 2026).ok_or("JulianWeekDay failed")?;
        for day in 1..=u32::from(days) {
            ensure!(datebrowser.JulianWeekDay(day, month, 2026) == Some((first + day as u16 - 1) % 7));
        }
    }
    // Any year is taken.
    for year in [i32::MIN, -1, 0, 1, 1582, 1978, i32::MAX] {
        let _ = datebrowser.JulianLeapYear(year);
        for month in 1..=12 {
            ensure!(datebrowser.JulianMonthDays(month, year).is_some());
            ensure!(datebrowser.JulianWeekDay(31, month, year).is_some());
        }
    }
    Ok(())
}
