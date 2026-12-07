//! `colorwheel.gadget`: colour space conversion.

use super::reaction::load;
use crate::Check;
use amiga_sys::types::{ColorWheelHSB, ColorWheelRGB};
use amiga_sys::Colorwheel;

pub fn check() -> Check {
    let Some(_loaded) = load(c"gadgets/colorwheel.gadget") else { return Ok(()) };
    let colorwheel = Colorwheel::open(0).map_err(|error| error.to_string())?;
    ensure!(colorwheel.version() >= 39);
    // The library computes with 16 bits: compare the top byte.
    let rgb = |hue, saturation, brightness| {
        let mut rgb = ColorWheelRGB { cw_Red: 1, cw_Green: 2, cw_Blue: 3 };
        colorwheel.ConvertHSBToRGB(&ColorWheelHSB { cw_Hue: hue, cw_Saturation: saturation, cw_Brightness: brightness }, &mut rgb);
        (rgb.cw_Red >> 24, rgb.cw_Green >> 24, rgb.cw_Blue >> 24)
    };
    let hsb = |red, green, blue| {
        let mut hsb = ColorWheelHSB { cw_Hue: 1, cw_Saturation: 2, cw_Brightness: 3 };
        colorwheel.ConvertRGBToHSB(&ColorWheelRGB { cw_Red: red, cw_Green: green, cw_Blue: blue }, &mut hsb);
        (hsb.cw_Hue >> 24, hsb.cw_Saturation >> 24, hsb.cw_Brightness >> 24)
    };
    // Hue 0 is red; no saturation is white; no brightness is black.
    ensure!(rgb(0, !0, !0) == (0xff, 0, 0));
    ensure!(rgb(0x1234_5678, 0, !0) == (0xff, 0xff, 0xff));
    ensure!(rgb(0x1234_5678, !0, 0) == (0, 0, 0));
    ensure!(rgb(0x5555_5555, !0, !0).1 == 0xff && rgb(0xaaaa_aaaa, !0, !0).2 == 0xff);
    let red = hsb(!0, 0, 0);
    ensure!((red.0 == 0 || red.0 == 0xff) && red.1 == 0xff && red.2 == 0xff);
    ensure!(hsb(0, 0, 0).2 == 0);
    let white = hsb(!0, !0, !0);
    ensure!(white.1 == 0 && white.2 == 0xff);
    // Every extreme is taken.
    for value in [0, 1, 0x7fff_ffff, 0x8000_0000, !0] {
        rgb(value, value, value);
        rgb(value, !value, value);
        hsb(value, value, !value);
        hsb(!value, value, value);
    }
    Ok(())
}
