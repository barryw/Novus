//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn numbers(utility: &Utility) {
    // Reviewed and `safe` methods need no unsafe.
    let _: (i32, u32) = (utility.SMult32(-3, 4), utility.UMult32(3, 4));
    let _: Option<(i32, i32)> = utility.SDivMod32(-7, 2);
    let _: Option<(u32, u32)> = utility.UDivMod32(7, 0);
    let _: (u8, u8) = (utility.ToUpper(b'a'), utility.ToLower(b'A'));
    if let Some(v39) = utility.v39() {
        let _: (i64, u64, u32) = (v39.SMult64(1, 2), v39.UMult64(1, 2), v39.GetUniqueID());
    }
    if let Some(v47) = utility.v47() {
        let _: Option<(i32, i32)> = v47.SDivMod64(-1, 0xffff_fff9, 2);
        let _: Option<(u32, u32)> = v47.UDivMod64(1, 0, 2);
        // A level also has every older vector.
        let _ = v47.UDivMod32(1, 1);
    }
}

fn text_and_dates(utility: &Utility) {
    let _: i32 = utility.Stricmp(c"a", c"B");
    let _: i32 = utility.Strnicmp(c"abc", c"ABD", 2);
    let mut date = t::ClockData { sec: 0, min: 0, hour: 0, mday: 0, month: 0, year: 0, wday: 0 };
    utility.Amiga2Date(0, &mut date);
    let _: Option<u32> = utility.CheckDate(&date);
    // SAFETY: compile-only.
    let _: u32 = unsafe { utility.Date2Amiga(&date) };
}

fn main() {
    let _ = (numbers as fn(_), text_and_dates as fn(_));
}
