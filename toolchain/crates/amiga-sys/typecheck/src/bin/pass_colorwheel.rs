//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(colorwheel: &Colorwheel) -> t::ColorWheelHSB {
    let mut rgb = t::ColorWheelRGB { cw_Red: 0, cw_Green: 0, cw_Blue: 0 };
    let mut hsb = t::ColorWheelHSB { cw_Hue: 0, cw_Saturation: !0, cw_Brightness: !0 };
    colorwheel.ConvertHSBToRGB(&hsb, &mut rgb);
    colorwheel.ConvertRGBToHSB(&rgb, &mut hsb);
    hsb
}
fn main() {}
