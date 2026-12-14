//! Picasso96 API vectors reviewed against `Picasso96API_lib.fd` and
//! `libraries/Picasso96.h` in the A1200 RTG SDK.

use crate::types as t;

/// Library name passed to Exec OpenLibrary.
pub const NAME: &core::ffi::CStr = c"Picasso96API.library";
/// Picasso96 library base.
pub type Base = *mut t::Library;
/// `p96GetModeIDAttr`: pixel format attribute.
pub const P96IDA_RGBFORMAT: u32 = 5;
/// `p96GetModeIDAttr`: mode belongs to Picasso96.
pub const P96IDA_ISP96: u32 = 6;
/// `p96GetModeIDAttr`: pointer to NUL-terminated board name.
pub const P96IDA_BOARDNAME: u32 = 9;
/// `RGBFB_CLUT`: palette-indexed pixel format.
pub const RGBFB_CLUT: u32 = 1;
/// `RGBFB_R5G6B5`: 16-bit RGB565 pixel format.
pub const RGBFB_R5G6B5: u32 = 10;

/// Read one Picasso96 display-mode attribute (library vector -84).
///
/// # Safety
/// `base` must be an open Picasso96API.library base, version 2 or later.
/// `mode` must be a display ID returned by graphics.library. A board-name
/// result is a pointer and remains valid only while its mode and library do.
#[inline(always)]
pub unsafe fn get_mode_id_attr(base: Base, mode: u32, attribute: u32) -> u32 {
    let result: u32;
    // SAFETY: caller supplies the library base and mode ID. Registers follow
    // the Picasso96 FD: d0/d1 in, d0 out; vectors may clobber d1/a0/a1.
    unsafe {
        core::arch::asm!(
            "move.l %a6, -(%sp)",
            "move.l {base}, %a6",
            "jsr (-84, %a6)",
            "move.l (%sp)+, %a6",
            base = in(reg) base as u32,
            inlateout("d0") mode => result,
            inlateout("d1") attribute => _,
            lateout("a0") _,
            lateout("a1") _,
        );
    }
    result
}
