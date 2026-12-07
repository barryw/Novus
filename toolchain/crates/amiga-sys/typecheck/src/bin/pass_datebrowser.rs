//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(datebrowser: &Datebrowser) -> Option<u16> {
    let class: Option<NonNull<t::Class>> = datebrowser.DATEBROWSER_GetClass();
    let leap: bool = datebrowser.JulianLeapYear(2024);
    let days: u16 = datebrowser.JulianMonthDays(2, 2024)?;
    let weekday: u16 = datebrowser.JulianWeekDay(29, 2, 2024)?;
    Some(days + weekday)
}
fn main() {}
