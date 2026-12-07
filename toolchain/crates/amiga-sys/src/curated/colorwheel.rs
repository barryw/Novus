// Reviewed methods of the colorwheel.gadget handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 colorwheel_gc.doc Autodocs.

impl Library {
    /// Converts a colour from hue, saturation and brightness to red, green
    /// and blue (`ConvertHSBToRGB`), writing `rgb`. Every component uses the
    /// full 32 bits; the library computes with 16, so low bits are lost.
    ///
    /// ```no_run
    /// use amiga_sys::types::{ColorWheelHSB, ColorWheelRGB};
    /// let colorwheel = amiga_sys::Colorwheel::open(39)?;
    /// let red = ColorWheelHSB { cw_Hue: 0, cw_Saturation: !0, cw_Brightness: !0 };
    /// let mut rgb = ColorWheelRGB { cw_Red: 0, cw_Green: 0, cw_Blue: 0 };
    /// colorwheel.ConvertHSBToRGB(&red, &mut rgb);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn ConvertHSBToRGB(&self, hsb: &t::ColorWheelHSB, rgb: &mut t::ColorWheelRGB) {
        // SAFETY: both structures are three plain numbers; one is read and
        // the other written during the call.
        unsafe { ConvertHSBToRGB(self.as_raw(), hsb, rgb) };
    }

    /// Converts a colour from red, green and blue to hue, saturation and
    /// brightness (`ConvertRGBToHSB`), writing `hsb`. The library computes
    /// with 16 bits, so low bits are lost.
    pub fn ConvertRGBToHSB(&self, rgb: &t::ColorWheelRGB, hsb: &mut t::ColorWheelHSB) {
        // SAFETY: both structures are three plain numbers; one is read and
        // the other written during the call.
        unsafe { ConvertRGBToHSB(self.as_raw(), rgb, hsb) };
    }
}
