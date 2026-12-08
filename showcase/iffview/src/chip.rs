//! Bitplanes, colour registers and the display's own structures: the places
//! where graphics.library hands out memory and pointers instead of values.
//! One of the two modules of this program with `unsafe` code; what it offers
//! the rest is safe.

use crate::ilbm::{Rgb, row_bytes};
use amiga_sys::Graphics;
use amiga_sys::graphics::{self, BitMap, RastPort, V39};
use amiga_sys::intuition::Screen;
use amiga_sys::types as t;
use core::ptr::NonNull;

/// A bitmap of this program's own in chip memory, whose rows can be read and
/// written as bytes. It is freed when dropped.
pub struct Planar<'g> {
    gfx: &'g Graphics,
    bitmap: BitMap<'g>,
    width: u16,
    height: u16,
    depth: u8,
    /// Bytes from one row of a plane to the next.
    stride: usize,
}

impl<'g> Planar<'g> {
    /// A cleared bitmap: from `AllocBitMap` where graphics.library has it,
    /// from `InitBitMap` and `AllocRaster` before. `None` without chip
    /// memory or for a size the blitter does not handle.
    pub fn new(gfx: &'g Graphics, gfx39: Option<&'g V39<'g>>, width: u16, height: u16, depth: u8) -> Option<Planar<'g>> {
        let bitmap = match gfx39 {
            Some(v39) => {
                let bitmap = v39.AllocBitMap(width as u32, height as u32, depth as u32, t::BMF_CLEAR, None)?;
                // The rows below are addressed plane by plane.
                if v39.GetBitMapAttr(&bitmap, t::BMA_FLAGS) & t::BMF_INTERLEAVED != 0 {
                    return None;
                }
                bitmap
            }
            None => gfx.InitBitMap(depth as i8, width, height)?,
        };
        // SAFETY: the guard keeps the BitMap structure allocated; nothing else knows it.
        let raw = unsafe { bitmap.as_raw().as_ref() };
        let whole = raw.BytesPerRow as usize >= row_bytes(width) && raw.Rows >= height && raw.Depth >= depth;
        let planes = raw.Planes[..depth as usize].iter().all(|plane| !plane.is_null());
        (whole && planes).then_some(Planar { gfx, bitmap, width, height, depth, stride: raw.BytesPerRow as usize })
    }

    fn row_pointer(&self, plane: usize, y: usize) -> *mut u8 {
        assert!(plane < self.depth as usize && y < self.height as usize, "row outside the bitmap");
        // SAFETY: `new` made sure this plane exists and holds `stride` bytes
        // for each of at least `height` rows, so the row is inside it.
        unsafe { (*self.bitmap.as_raw().as_ptr()).Planes[plane].add(y * self.stride) }
    }

    /// One row of one plane: the bytes that hold the picture's width.
    pub fn row(&self, plane: usize, y: usize) -> &[u8] {
        let row = self.row_pointer(plane, y);
        self.gfx.WaitBlit();
        // SAFETY: the row is `row_bytes(width)` bytes of this bitmap's own
        // plane. The blitter has finished, and nothing writes the bitmap
        // while it is borrowed: `row_mut` and `copy_from` need `&mut self`.
        unsafe { core::slice::from_raw_parts(row, row_bytes(self.width)) }
    }

    /// One row of one plane, to write.
    pub fn row_mut(&mut self, plane: usize, y: usize) -> &mut [u8] {
        let row = self.row_pointer(plane, y);
        self.gfx.WaitBlit();
        // SAFETY: as for `row`, and the exclusive borrow means no blit reads
        // the bitmap while the slice lives.
        unsafe { core::slice::from_raw_parts_mut(row, row_bytes(self.width)) }
    }

    /// Copies a rectangle of this bitmap into a RastPort (`BltBitMapRastPort`).
    pub fn draw(&self, port: &RastPort<'_>, source: (i32, i32), target: (i32, i32), size: (i32, i32)) -> bool {
        let word = |value: i32| i16::try_from(value).ok();
        let (Some(sx), Some(sy), Some(tx), Some(ty), Some(w), Some(h)) = (word(source.0), word(source.1), word(target.0), word(target.1), word(size.0), word(size.1)) else {
            return false;
        };
        self.gfx.BltBitMapRastPort(&self.bitmap, sx, sy, port, tx, ty, w, h, 0xC0)
    }

    /// Copies a rectangle of another bitmap to the top left corner of this
    /// one (`BltBitMap`), all planes, and waits for the blitter.
    pub fn copy_from(&mut self, source: &BitMap<'_>, x: i16, y: i16, width: i16, height: i16) -> bool {
        let copied = self.gfx.BltBitMap(source, x, y, &self.bitmap, 0, 0, width, height, 0xC0, 0xFF).is_some();
        self.gfx.WaitBlit();
        copied
    }
}

/// Borrows a bitmap the system made, if the blitter vectors can use it.
///
/// # Safety
/// `bitmap` must be a valid bitmap that stays valid, with its planes, for
/// `'x`. Before graphics.library 39, which cannot say whether a bitmap is a
/// standard one, it must be planar and in chip memory.
pub unsafe fn standard<'x>(gfx: &'x Graphics, bitmap: NonNull<t::BitMap>) -> Option<BitMap<'x>> {
    let (base, raw) = (gfx.as_raw(), bitmap.as_ptr());
    // SAFETY: the base is open and the bitmap valid, by the caller's promise;
    // `GetBitMapAttr` exists from version 39.
    unsafe {
        let flags = if gfx.version() >= 39 { graphics::GetBitMapAttr(base, raw, t::BMA_FLAGS) } else { t::BMF_STANDARD };
        if flags & t::BMF_STANDARD == 0 {
            return None;
        }
        let (row, rows, depth) = ((*raw).BytesPerRow as u32, (*raw).Rows as u32, (*raw).Depth as u32);
        // The limits `BitMap::from_raw` sets for each blitter.
        let fits = if (*base).ChipRevBits0 as u32 & t::GFXF_BIG_BLITS != 0 {
            row <= 4095 && (flags & t::BMF_INTERLEAVED == 0 || rows * depth <= 32768)
        } else {
            row * 8 <= 992 && rows <= 1024
        };
        if !fits || !(1..=8).contains(&depth) {
            return None;
        }
        // SAFETY: a standard bitmap within the limits, valid for 'x; not owned.
        Some(BitMap::from_raw(gfx, bitmap, false))
    }
}

/// The first `count` colours a screen shows, as its colour map has them.
pub fn screen_palette(gfx: &Graphics, gfx39: Option<&V39<'_>>, screen: &Screen<'_>, count: usize) -> Vec<Rgb> {
    let Some(map) = screen.color_map(gfx) else { return Vec::new() };
    let entries = map.len();
    let count = count.min(entries);
    match gfx39 {
        Some(v39) => {
            let mut table = vec![[0u32; 3]; count];
            if !v39.GetRGB32(&map, 0, &mut table) {
                return Vec::new();
            }
            table.iter().map(|colour| colour.map(|part| (part >> 24) as u8)).collect()
        }
        None => (0..count)
            .filter_map(|entry| gfx.GetRGB4(&map, entry as i32))
            .map(|colour| [8, 4, 0].map(|shift| (colour >> shift & 15) as u8 * 17))
            .collect(),
    }
}
