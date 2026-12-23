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
    /// Native big-endian R5G6B5.
    pub const RGB565: Self = Self(10);

    /// Accept the twelve packed RGB formats; CLUT and YUV use other layouts.
    pub fn from_p96(id: u32) -> Option<Self> {
        (2..=13).contains(&id).then_some(Self(id as u8))
    }

    /// Number of bytes per pixel in the packed array.
    pub fn bytes_per_pixel(self) -> usize {
        match self.0 {
            2 | 3 => 3,
            6..=9 => 4,
            _ => 2,
        }
    }

    fn depth(self) -> u16 {
        match self.0 {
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
        // Initialize visible storage before row_mut can form any Rust slices.
        bitmap.with_locked_rows(|rows| {
            for y in 0..rows.height {
                unsafe {
                    rows.memory
                        .as_ptr()
                        .add(usize::from(y) * rows.pitch)
                        .write_bytes(0, rows.width_bytes)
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
        let extent = pitch
            .checked_mul(usize::from(self.height - 1))?
            .checked_add(width_bytes)?;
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
        let (width, height) = size;
        if width == 0 || height == 0 || pitch <= 0 {
            return false;
        }
        let x_end = usize::from(source.0) + usize::from(width);
        let rows = usize::from(source.1) + usize::from(height);
        let row_end = x_end * format.bytes_per_pixel();
        if row_end > pitch as usize
            || rows > i16::MAX as usize
            || usize::from(destination.0) + usize::from(width) > usize::from(self.width)
            || usize::from(destination.1) + usize::from(height) > usize::from(self.height)
            || (rows - 1) * pitch as usize + row_end > bytes.len()
        {
            return false;
        }
        let render = p96::RenderInfo {
            memory: bytes.as_ptr().cast_mut().cast(),
            bytes_per_row: pitch,
            pad: 0,
            rgb_format: format.0.into(),
        };
        let gfx = self.api.graphics.raw().cast();
        let mut rp = core::mem::MaybeUninit::<t::RastPort>::zeroed();
        // SAFETY: InitRastPort initializes this private layerless port; pixel storage
        // and both rectangles remain live and in bounds until WaitBlit completes.
        unsafe {
            graphics::InitRastPort(gfx, rp.as_mut_ptr());
            (*rp.as_mut_ptr()).BitMap = self.raw;
            graphics::WaitBlit(gfx);
            p96::write_pixel_array(
                self.api.p96.raw(),
                &render,
                source.0,
                source.1,
                rp.as_mut_ptr(),
                destination.0,
                destination.1,
                width,
                height,
            );
            graphics::WaitBlit(gfx);
        }
        true
    }
}
