//! Picasso96 API vectors reviewed against `Picasso96API_lib.fd` and
//! `libraries/Picasso96.h` in the A1200 RTG SDK.

use crate::types as t;

/// Library name passed to Exec OpenLibrary.
pub const NAME: &core::ffi::CStr = c"Picasso96API.library";
/// Private system-memory bitmap, never placed on the graphics card.
pub const BMF_USERPRIVATE: u32 = 0x8000;
/// Picasso96 library base.
pub type Base = *mut t::Library;
/// `p96GetModeIDAttr`: pixel format attribute.
pub const P96IDA_RGBFORMAT: u32 = 5;
/// `p96GetModeIDAttr`: mode belongs to Picasso96.
pub const P96IDA_ISP96: u32 = 6;
/// `p96GetModeIDAttr`: pointer to NUL-terminated board name.
pub const P96IDA_BOARDNAME: u32 = 9;
/// `p96GetBitMapAttr`: active bitmap RGB format.
pub const P96BMA_RGBFORMAT: u32 = 7;
/// `p96GetBitMapAttr`: bitmap belongs to Picasso96.
pub const P96BMA_ISP96: u32 = 8;
/// `p96GetBitMapAttr`: bitmap storage is on its Picasso96 board.
pub const P96BMA_ISONBOARD: u32 = 9;
/// `RGBFB_CLUT`: palette-indexed pixel format.
pub const RGBFB_CLUT: u32 = 1;
/// `RGBFB_R5G6B5`: 16-bit RGB565 pixel format.
pub const RGBFB_R5G6B5: u32 = 10;

/// Read one Picasso96 bitmap attribute (library vector -42).
///
/// # Safety
/// `base` must be an open Picasso96API.library base, version 2 or later.
/// `bitmap` must remain live for the call.
#[inline(always)]
pub unsafe fn get_bitmap_attr(base: Base, bitmap: *mut t::BitMap, attribute: u32) -> u32 {
    let result: u32;
    // SAFETY: registers and vector follow Picasso96API_lib.fd: a0/d0 in, d0 out.
    unsafe {
        core::arch::asm!(
            "move.l %a6, -(%sp)",
            "move.l {base}, %a6",
            "jsr (-42, %a6)",
            "move.l (%sp)+, %a6",
            base = in(reg) base as u32,
            inlateout("a0") bitmap as u32 => _,
            inlateout("d0") attribute => result,
            lateout("d1") _,
            lateout("a1") _,
        );
    }
    result
}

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

/// Write one pixel through Picasso96API.library vector -114.
///
/// # Safety
/// `base` must be open at version 2 or later and `rastport` must belong to a
/// live P96 screen. Coordinates must be inside that screen.
pub unsafe fn write_pixel(base: Base, rastport: *mut t::RastPort, x: u16, y: u16, color: u32) -> u32 {
    let result: u32;
    // SAFETY: registers and vector follow Picasso96API_lib.fd.
    unsafe {
        core::arch::asm!(
            "move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-114, %a6)", "move.l (%sp)+, %a6",
            base = in(reg) base as u32,
            inlateout("a1") rastport as u32 => _,
            inlateout("d0") x as u32 => result,
            inlateout("d1") y as u32 => _,
            inlateout("d2") color => _,
            lateout("a0") _,
        );
    }
    result
}

/// Read one pixel through Picasso96API.library vector -120.
///
/// # Safety
/// `base` must be open at version 2 or later and `rastport` must belong to a
/// live P96 screen. Coordinates must be inside that screen.
pub unsafe fn read_pixel(base: Base, rastport: *mut t::RastPort, x: u16, y: u16) -> u32 {
    let result: u32;
    // SAFETY: registers and vector follow Picasso96API_lib.fd.
    unsafe {
        core::arch::asm!(
            "move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-120, %a6)", "move.l (%sp)+, %a6",
            base = in(reg) base as u32,
            inlateout("a1") rastport as u32 => _,
            inlateout("d0") x as u32 => result,
            inlateout("d1") y as u32 => _,
            lateout("a0") _,
        );
    }
    result
}

/// Fill a rectangle through Picasso96API.library vector -126.
///
/// # Safety
/// `base` must be open at version 2 or later and `rastport` must belong to a
/// live P96 screen. Inclusive coordinates must be inside that screen.
pub unsafe fn rect_fill(base: Base, rastport: *mut t::RastPort, min_x: u16, min_y: u16, max_x: u16, max_y: u16, color: u32) {
    // SAFETY: registers and vector follow Picasso96API_lib.fd.
    unsafe {
        core::arch::asm!(
            "move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-126, %a6)", "move.l (%sp)+, %a6",
            base = in(reg) base as u32,
            inlateout("a1") rastport as u32 => _,
            inlateout("d0") min_x as u32 => _,
            inlateout("d1") min_y as u32 => _,
            inlateout("d2") max_x as u32 => _,
            inlateout("d3") max_y as u32 => _,
            inlateout("d4") color => _,
            lateout("a0") _,
        );
    }
}

/// Picasso96 pixel-array descriptor from `libraries/Picasso96.h`.
#[repr(C)]
pub struct RenderInfo {
    /// First byte of the caller-owned pixel array.
    pub memory: *mut core::ffi::c_void,
    /// Byte distance between rows; Picasso96 defines this as a signed WORD.
    pub bytes_per_row: i16,
    /// Reserved by Picasso96.
    pub pad: i16,
    /// One of the `RGBFB_*` pixel formats.
    pub rgb_format: u32,
}

const _: () = {
    assert!(core::mem::size_of::<RenderInfo>() == 12);
    assert!(core::mem::offset_of!(RenderInfo, rgb_format) == 8);
};

/// Copy pixels into a P96 RastPort through library vector -102.
///
/// # Safety
/// `base` must be an open Picasso96API.library version 2 or later. `render`
/// must describe readable memory spanning the requested source rectangle;
/// `rastport` must belong to a live P96 bitmap spanning the destination.
/// Source storage must stay live until P96 finishes the transfer.
#[inline(always)]
pub unsafe fn write_pixel_array(
    base: Base, render: *const RenderInfo, src_x: u16, src_y: u16,
    rastport: *mut t::RastPort, dest_x: u16, dest_y: u16, width: u16, height: u16,
) {
    let mut registers = [0; 14];
    registers[..6].copy_from_slice(&[u32::from(src_x), u32::from(src_y),
        u32::from(dest_x), u32::from(dest_y), u32::from(width), u32::from(height)]);
    registers[8] = render as u32;
    registers[9] = rastport as u32;
    // SAFETY: the caller supplies a live vector and buffers matching its FD contract.
    unsafe { crate::vector::call::<-102>(base, registers) };
}

/// Three borrowed source channels as specified by Picasso96API.
#[repr(C)]
pub struct TrueColorInfo {
    /// Byte distance between adjacent pixels.
    pub pixel_distance: u32,
    /// Byte distance between rows.
    pub bytes_per_row: u32,
    /// First red byte in the caller-owned source.
    pub red_data: *const u8,
    /// First green byte in the caller-owned source.
    pub green_data: *const u8,
    /// First blue byte in the caller-owned source.
    pub blue_data: *const u8,
}

const _: () = {
    assert!(core::mem::size_of::<TrueColorInfo>() == 20);
    assert!(core::mem::offset_of!(TrueColorInfo, red_data) == 8);
};

/// Write RGB channels to a Picasso96 RastPort using vector -132.
///
/// # Safety
/// The vector must exist, the destination must span the requested rectangle,
/// and all three channel buffers must cover it and remain live until completion.
pub unsafe fn write_true_color_data(
    base: Base, channels: &TrueColorInfo, src_x: u16, src_y: u16,
    rastport: *mut t::RastPort, dest_x: u16, dest_y: u16, width: u16, height: u16,
) {
    let mut registers = [0u32; 14];
    registers[0] = u32::from(src_x);
    registers[1] = u32::from(src_y);
    registers[2] = u32::from(dest_x);
    registers[3] = u32::from(dest_y);
    registers[4] = u32::from(width);
    registers[5] = u32::from(height);
    registers[8] = channels as *const TrueColorInfo as u32;
    registers[9] = rastport as u32;
    // SAFETY: register assignment matches Picasso96API_lib.fd.
    unsafe { crate::vector::call::<-132>(base, registers); }
}

/// Copy pixels out of a P96 RastPort through library vector -108.
///
/// # Safety
/// `base` must be an open Picasso96API.library version 2 or later. `render`
/// must describe writable memory spanning the destination rectangle;
/// `rastport` must belong to a live P96 bitmap spanning the source. Storage
/// must stay live until P96 finishes the transfer.
#[inline(always)]
pub unsafe fn read_pixel_array(
    base: Base, render: *mut RenderInfo, dest_x: u16, dest_y: u16,
    rastport: *mut t::RastPort, src_x: u16, src_y: u16, width: u16, height: u16,
) {
    let mut registers = [0; 14];
    registers[..6].copy_from_slice(&[u32::from(dest_x), u32::from(dest_y),
        u32::from(src_x), u32::from(src_y), u32::from(width), u32::from(height)]);
    registers[8] = render as u32;
    registers[9] = rastport as u32;
    // SAFETY: the caller supplies a live vector and buffers matching its FD contract.
    unsafe { crate::vector::call::<-108>(base, registers) };
}

/// Allocate a bitmap with the supplied P96 flags and format (vector -30).
///
/// # Safety
/// The base must be open at V2; dimensions, depth and format must be compatible.
/// Release a non-null result with `free_bitmap` on the same base.
pub unsafe fn alloc_bitmap(base: Base, width: u16, height: u16, depth: u16, flags: u32, format: u32) -> *mut t::BitMap {
    let mut regs = [0; 14];
    regs[..4].copy_from_slice(&[width.into(), height.into(), depth.into(), flags]);
    regs[7] = format; // d7; a0 is the null friend bitmap.
    unsafe { crate::vector::call::<-30>(base, regs) as *mut t::BitMap }
}

/// Free an owned, unlocked P96 bitmap (vector -36).
///
/// # Safety
/// The bitmap must belong to this open base, with all drawing complete.
pub unsafe fn free_bitmap(base: Base, bitmap: *mut t::BitMap) {
    let mut regs = [0; 14];
    regs[8] = bitmap as u32;
    unsafe { crate::vector::call::<-36>(base, regs); }
}

/// Lock bitmap storage and fill its render descriptor (vector -48).
///
/// # Safety
/// Both base and bitmap must be live. Unlock every nonzero result.
pub unsafe fn lock_bitmap(base: Base, bitmap: *mut t::BitMap, render: &mut RenderInfo) -> i32 {
    let mut regs = [0; 14];
    regs[0] = core::mem::size_of::<RenderInfo>() as u32;
    regs[8] = bitmap as u32;
    regs[9] = render as *mut RenderInfo as u32;
    unsafe { crate::vector::call::<-48>(base, regs) as i32 }
}

/// Release a P96 bitmap lock (vector -54).
///
/// # Safety
/// Use the same base, bitmap and nonzero key as the successful lock.
pub unsafe fn unlock_bitmap(base: Base, bitmap: *mut t::BitMap, key: i32) {
    let mut regs = [0; 14];
    regs[0] = key as u32;
    regs[8] = bitmap as u32;
    unsafe { crate::vector::call::<-54>(base, regs); }
}
