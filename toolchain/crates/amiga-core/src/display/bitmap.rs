//! Owned private Picasso96 bitmaps and checked packed-pixel transfers.
use super::{Picasso96, Resource};
use amiga_sys::{
    self as sys,
    exit::{Reserved, Tracked},
    graphics, p96, types as t,
};
use core::{marker::PhantomData, ptr::NonNull};

/// A packed RGB or BGR format from the Picasso96 header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackedFormat(u8);

impl PackedFormat {
    /// One indexed byte per pixel.
    pub const CLUT8: Self = Self(1);

    /// Native big-endian R5G6B5.
    pub const RGB565: Self = Self(10);

    /// Accept the twelve packed RGB formats; CLUT and YUV use other layouts.
    pub fn from_p96(id: u32) -> Option<Self> {
        (2..=13).contains(&id).then_some(Self(id as u8))
    }

    /// Number of bytes per pixel in the packed array.
    pub fn bytes_per_pixel(self) -> usize {
        match self.0 {
            1 => 1,
            2 | 3 => 3,
            6..=9 => 4,
            _ => 2,
        }
    }

    fn depth(self) -> u16 {
        match self.0 {
            1 => 8,
            2 | 3 => 24,
            6..=9 => 32,
            5 | 11 | 13 => 15,
            _ => 16,
        }
    }
}

/// Cleared bitmap owned by P96 and stored in ordinary system memory.
pub struct PrivateBitmap<'a> {
    api: &'a Picasso96,
    raw: *mut t::BitMap,
    held: Tracked<Resource>,
    width: u16,
    height: u16,
    format: PackedFormat,
}

/// Mutable visible rows, borrowed for the duration of one bitmap lock.
pub struct LockedRows<'a> {
    memory: NonNull<u8>,
    pitch: usize,
    width_bytes: usize,
    height: u16,
    borrow: PhantomData<&'a mut [u8]>,
}

impl LockedRows<'_> {
    /// Stored byte pitch reported by the locked bitmap.
    pub fn pitch(&self) -> usize {
        self.pitch
    }

    /// One complete stored scanline of this private bitmap, including pitch padding.
    pub fn stored_row_mut(&mut self, y: u16) -> Option<&mut [u8]> {
        if y >= self.height {
            return None;
        }
        // SAFETY: the private allocation covers height full scanlines. Its
        // stored bytes were initialized before the bitmap was returned.
        Some(unsafe {
            core::slice::from_raw_parts_mut(
                self.memory.as_ptr().add(usize::from(y) * self.pitch),
                self.pitch,
            )
        })
    }

    /// Visible pixel bytes of one row, excluding the P96 alignment padding.
    pub fn row_mut(&mut self, y: u16) -> Option<&mut [u8]> {
        if y >= self.height {
            return None;
        }
        // SAFETY: the lock checked stride and extent; the exclusive borrow selects one live row.
        Some(unsafe {
            core::slice::from_raw_parts_mut(
                self.memory.as_ptr().add(usize::from(y) * self.pitch),
                self.width_bytes,
            )
        })
    }
}

impl Picasso96 {
    /// Allocate a cleared private bitmap. Only off-board P96 storage is admitted.
    pub fn private_bitmap(
        &self,
        width: u16,
        height: u16,
        format: PackedFormat,
    ) -> Option<PrivateBitmap<'_>> {
        let row = usize::from(width).checked_mul(format.bytes_per_pixel())?;
        if width == 0 || height == 0 || height > i16::MAX as u16 || row > i16::MAX as usize {
            return None;
        }
        let node = Reserved::<Resource>::new()?;
        let base = self.p96.raw();
        // SAFETY: dimensions fit signed RastPort coordinates and RenderInfo pitch.
        let raw = unsafe {
            p96::alloc_bitmap(
                base,
                width,
                height,
                format.depth(),
                p96::BMF_USERPRIVATE,
                u32::from(format.0),
            )
        };
        if raw.is_null() {
            return None;
        }
        let held = unsafe { node.list(Resource::P96Bitmap { base, raw }, self.p96.parent()) };
        if unsafe { p96::get_bitmap_attr(base, raw, p96::P96BMA_ISP96) } == 0
            || unsafe { p96::get_bitmap_attr(base, raw, p96::P96BMA_ISONBOARD) } != 0
        {
            return None;
        }
        let mut bitmap = PrivateBitmap {
            api: self,
            raw,
            held,
            width,
            height,
            format,
        };
        // Private P96 bitmaps can contain a debug pattern even with BMF_CLEAR.
        // Initialize full scanlines before exposing them as Rust slices.
        bitmap.with_locked_rows(|rows| {
            for y in 0..rows.height {
                unsafe {
                    rows.memory
                        .as_ptr()
                        .add(usize::from(y) * rows.pitch)
                        .write_bytes(0, rows.pitch)
                };
            }
        })?;
        Some(bitmap)
    }
}

impl PrivateBitmap<'_> {
    /// Wait for drawing, lock once, and release the lock when the callback returns.
    pub fn with_locked_rows<R>(
        &mut self,
        visit: impl FnOnce(&mut LockedRows<'_>) -> R,
    ) -> Option<R> {
        let base = self.api.p96.raw();
        let node = Reserved::<Resource>::new()?;
        let mut render = p96::RenderInfo {
            memory: core::ptr::null_mut(),
            bytes_per_row: 0,
            pad: 0,
            rgb_format: 0,
        };
        // SAFETY: the owned bitmap and its libraries remain live through the registered lock.
        unsafe { graphics::WaitBlit(self.api.graphics.raw().cast()) };
        let key = unsafe { p96::lock_bitmap(base, self.raw, &mut render) };
        if key == 0 {
            return None;
        }
        let _lock = unsafe {
            node.list(
                Resource::P96Lock {
                    base,
                    raw: self.raw,
                    key,
                },
                self.held.parent(),
            )
        };
        let memory = NonNull::new(render.memory.cast::<u8>())?;
        let pitch = usize::try_from(render.bytes_per_row).ok()?;
        let width_bytes = usize::from(self.width) * self.format.bytes_per_pixel();
        let extent = pitch.checked_mul(usize::from(self.height))?;
        if render.rgb_format != u32::from(self.format.0)
            || pitch < width_bytes
            || extent > isize::MAX as usize
        {
            return None;
        }
        let last = (memory.as_ptr() as usize).checked_add(extent - 1)?;
        // SAFETY: TypeOfMem queries addresses without dereferencing them. P96 owns the full allocation.
        let ordinary = unsafe {
            sys::TypeOfMem(sys::exec_base(), memory.as_ptr().cast())
                & sys::TypeOfMem(sys::exec_base(), last as *mut _)
        };
        if ordinary & (t::MEMF_FAST | t::MEMF_CHIP) == 0 {
            return None;
        }
        Some(visit(&mut LockedRows {
            memory,
            pitch,
            width_bytes,
            height: self.height,
            borrow: PhantomData,
        }))
    }

    /// Convert a rectangle from a positive-stride packed source to this bitmap.
    /// Coordinates and both buffer extents are checked before calling P96.
    pub fn write_packed(
        &mut self,
        format: PackedFormat,
        bytes: &[u8],
        pitch: i16,
        source: (u16, u16),
        destination: (u16, u16),
        size: (u16, u16),
    ) -> bool {
        if pitch <= 0 {
            return false;
        }
        self.copy_packed(format, bytes, 0, pitch, source, destination, size, None)
    }

    /// Copy a packed array with an explicit start offset, signed pitch and
    /// optional RastPort (write mask, draw mode). The offset identifies row zero.
    /// A row pitch must have magnitude 1 through 32767. Indexed copies require
    /// an indexed destination. Returns false if any extent or format is invalid.
    /// Bottom-up input uses one positive-pitch native transfer per row.
    pub fn copy_packed(
        &mut self,
        format: PackedFormat,
        bytes: &[u8],
        start: usize,
        pitch: i16,
        source: (u16, u16),
        destination: (u16, u16),
        size: (u16, u16),
        pens: Option<(u8, u8)>,
    ) -> bool {
        let bpp = format.bytes_per_pixel();
        if (format == PackedFormat::CLUT8) != (self.format == PackedFormat::CLUT8)
            || (usize::from(source.0) + usize::from(size.0)) * bpp
                > usize::from(pitch.unsigned_abs())
            || !source_fits(
                bytes.len(),
                start,
                source,
                size,
                bpp as u16,
                i32::from(pitch),
                bpp,
            )
        {
            return false;
        }
        let Some(forward_pitch) = pitch.checked_abs() else {
            return false;
        };
        // P96 2.300 does not implement bottom-up RenderInfo consistently.
        // For that layout submit individual source rows with a positive pitch.
        self.transfer(source, destination, size, pens, |base, rp| {
            let mut render = p96::RenderInfo {
                memory: bytes.as_ptr().wrapping_add(start).cast_mut().cast(),
                bytes_per_row: forward_pitch,
                pad: 0,
                rgb_format: format.0.into(),
            };
            if pitch > 0 {
                unsafe {
                    p96::write_pixel_array(
                        base,
                        &render,
                        source.0,
                        source.1,
                        rp,
                        destination.0,
                        destination.1,
                        size.0,
                        size.1,
                    )
                };
            } else {
                for row in 0..size.1 {
                    let row_offset =
                        usize::from(source.1 + row) * usize::from(forward_pitch as u16);
                    // Point at the checked first pixel so no row-base pointer falls
                    // before the slice when source_x is nonzero.
                    let first = bytes
                        .as_ptr()
                        .wrapping_add(start)
                        .wrapping_add(usize::from(source.0) * bpp)
                        .wrapping_sub(row_offset);
                    render.memory = first.cast_mut().cast();
                    unsafe {
                        p96::write_pixel_array(
                            base,
                            &render,
                            0,
                            0,
                            rp,
                            destination.0,
                            destination.1 + row,
                            size.0,
                            1,
                        )
                    };
                }
            }
        })
    }

    /// Copy three byte channels with a common pixel stride and row pitch.
    /// Each channel identifies its own slice and start offset. Channels can
    /// share storage, and a zero stride repeats a column or row.
    pub fn copy_rgb_channels(
        &mut self,
        channels: [(&[u8], usize); 3],
        pixel_stride: u16,
        pitch: u16,
        source: (u16, u16),
        destination: (u16, u16),
        size: (u16, u16),
        pens: Option<(u8, u8)>,
    ) -> bool {
        if self.format == PackedFormat::CLUT8
            || !self.api.p96.has_vector(-132)
            || channels.iter().any(|(buf, start)| {
                !source_fits(
                    buf.len(),
                    *start,
                    source,
                    size,
                    pixel_stride,
                    i32::from(pitch),
                    1,
                )
            })
        {
            return false;
        }
        let [red_data, green_data, blue_data] =
            channels.map(|(buf, start)| buf.as_ptr().wrapping_add(start));
        let info = p96::TrueColorInfo {
            red_data,
            green_data,
            blue_data,
            pixel_distance: pixel_stride.into(),
            bytes_per_row: pitch.into(),
        };
        self.transfer(source, destination, size, pens, |base, rp| unsafe {
            p96::write_true_color_data(
                base,
                &info,
                source.0,
                source.1,
                rp,
                destination.0,
                destination.1,
                size.0,
                size.1,
            )
        })
    }

    fn transfer(
        &mut self,
        source: (u16, u16),
        dest: (u16, u16),
        size: (u16, u16),
        pens: Option<(u8, u8)>,
        draw: impl FnOnce(p96::Base, *mut t::RastPort),
    ) -> bool {
        if size.0 == 0
            || size.1 == 0
            || source
                .0
                .checked_add(size.0)
                .is_none_or(|v| v > i16::MAX as u16)
            || source
                .1
                .checked_add(size.1)
                .is_none_or(|v| v > i16::MAX as u16)
            || dest.0.checked_add(size.0).is_none_or(|v| v > self.width)
            || dest.1.checked_add(size.1).is_none_or(|v| v > self.height)
            || pens.is_some_and(|(_, mode)| !matches!(mode, 0 | 1 | 2 | 4 | 5 | 6))
        {
            return false;
        }
        let gfx = self.api.graphics.raw().cast();
        let mut rp = core::mem::MaybeUninit::<t::RastPort>::zeroed();
        // SAFETY: private, layerless RastPort. Both borrowed buffers and the
        // bitmap remain live until WaitBlit completes.
        unsafe {
            graphics::InitRastPort(gfx, rp.as_mut_ptr());
            (*rp.as_mut_ptr()).BitMap = self.raw;
            if let Some((mask, mode)) = pens {
                (*rp.as_mut_ptr()).Mask = mask;
                (*rp.as_mut_ptr()).DrawMode = mode as i8;
            }
            graphics::WaitBlit(gfx);
            draw(self.api.p96.raw(), rp.as_mut_ptr());
            graphics::WaitBlit(gfx);
        }
        true
    }
}

#[path = "pixel_span.rs"]
mod pixel_span;
use pixel_span::source_fits;
