// Reviewed methods of the graphics.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 graphics.doc Autodocs.

use core::marker::PhantomData;
use core::mem::MaybeUninit;
use core::ptr::NonNull;

/// Who frees a [`BitMap`].
#[derive(Clone, Copy)]
enum Owner {
    /// Someone else: the guard only borrows it.
    Other,
    /// `FreeBitMap`.
    AllocBitMap,
    /// `FreeRaster` for each plane of this size, then `FreeVec` for the structure.
    InitBitMap { width: t::UWORD, height: t::UWORD },
}

/// A standard planar bitmap in chip memory. One made by [`V39::AllocBitMap`]
/// or [`Library::InitBitMap`] is freed when dropped, after the blitter has
/// finished with it.
pub struct BitMap<'a> {
    gfx: &'a Library,
    bitmap: NonNull<t::BitMap>,
    owner: Owner,
    /// True for the bitmap of a screen that is someone else's: nothing draws into it.
    read_only: bool,
}

impl<'a> BitMap<'a> {
    /// Wraps a bitmap obtained elsewhere. With `owned` it is freed with
    /// `FreeBitMap` when dropped.
    ///
    /// # Safety
    /// `bitmap` must be a standard Amiga bitmap (`BMF_STANDARD`: planar, in
    /// chip memory) whose `Depth` plane pointers all point to planes of
    /// `BytesPerRow` times `Rows` bytes, and stay so while the guard is used.
    /// Where `GfxBase->ChipRevBits0` lacks `GFXF_BIG_BLITS` it must not be
    /// wider than 992 or taller than 1024 pixels; elsewhere `BytesPerRow`
    /// must not exceed 4095 and, for an interleaved bitmap, `Rows` times
    /// `Depth` must not exceed 32768. With `owned`, `AllocBitMap` must have
    /// returned it and nothing else may free it.
    pub unsafe fn from_raw(gfx: &'a Library, bitmap: NonNull<t::BitMap>, owned: bool) -> Self {
        Self { gfx, bitmap, owner: if owned { Owner::AllocBitMap } else { Owner::Other }, read_only: false }
    }

    /// The bitmap a screen displays, for `intuition::Screen::bitmap`: `None`
    /// unless it is a standard bitmap all of which the blitter of this
    /// system handles. It is not freed when dropped.
    ///
    /// # Safety
    /// `bitmap` must be the bitmap of a screen that stays open for `'a`.
    pub(crate) unsafe fn of_screen(gfx: &'a Library, bitmap: NonNull<t::BitMap>, read_only: bool) -> Option<Self> {
        // SAFETY: the caller's.
        (unsafe { gfx.blitter_takes(bitmap.as_ptr()) } == Some(true)).then_some(Self { gfx, bitmap, owner: Owner::Other, read_only })
    }

    /// The bitmap, for raw vector calls.
    pub fn as_raw(&self) -> NonNull<t::BitMap> { self.bitmap }

    /// The width in pixels: `GetBitMapAttr` with `BMA_WIDTH` from V39,
    /// `BytesPerRow` times 8 before. It may be more than was asked for.
    pub fn width(&self) -> t::ULONG {
        // SAFETY: the guard keeps a valid standard bitmap.
        unsafe { self.gfx.extent(self.bitmap.as_ptr()).0 as t::ULONG }
    }

    /// The height in pixels: `GetBitMapAttr` with `BMA_HEIGHT` from V39, `Rows` before.
    pub fn height(&self) -> t::ULONG {
        // SAFETY: the guard keeps a valid standard bitmap.
        unsafe { self.gfx.extent(self.bitmap.as_ptr()).1 as t::ULONG }
    }

    /// The number of bitplanes (`Depth`).
    pub fn depth(&self) -> t::UBYTE {
        // SAFETY: the guard keeps a valid standard bitmap, whose fields may be read.
        unsafe { (*self.bitmap.as_ptr()).Depth }
    }

    /// True for the bitmap of a public screen from `intuition::Screen::bitmap`:
    /// it is a source for blits only, and `BltBitMap` refuses it as a destination.
    pub fn is_read_only(&self) -> bool { self.read_only }

    /// The planes of a bitmap from [`Library::InitBitMap`], for the
    /// processor to read and write: plane 0 first, each `BytesPerRow` bytes
    /// a row ([`BitMap::bytes_per_row`]) for `Rows` rows, the leftmost
    /// pixel of a byte in its top bit; the planes past the depth are empty.
    /// Waits for the blitter first (`WaitBlit`), so that no blit still reads
    /// or writes them, and none can start while they are borrowed.
    ///
    /// `None` for any other bitmap: the planes of one from `AllocBitMap`
    /// may be interleaved, overlapping in memory, and a borrowed one
    /// belongs to someone else.
    ///
    /// ```no_run
    /// let gfx = amiga_sys::Graphics::open(37)?;
    /// let mut bitmap = gfx.InitBitMap(2, 32, 4).ok_or("no chip memory")?;
    /// let stride = bitmap.bytes_per_row();
    /// let [plane0, plane1, ..] = bitmap.planes_mut().ok_or("not an InitBitMap bitmap")?;
    /// // Pen 3 at (9, 2): bit 6 of the second byte of row 2 in both planes.
    /// plane0[2 * stride + 1] |= 0x40;
    /// plane1[2 * stride + 1] |= 0x40;
    /// let rp = gfx.InitRastPort(&bitmap).ok_or("no memory")?;
    /// assert_eq!(gfx.ReadPixel(&rp, 9, 2), Some(3));
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn planes_mut(&mut self) -> Option<[&mut [u8]; 8]> {
        let Owner::InitBitMap { .. } = self.owner else { return None };
        // SAFETY: WaitBlit has no conditions.
        unsafe { WaitBlit(self.gfx.as_raw()) };
        // SAFETY: InitBitMap set up the structure, which the guard owns, with
        // `Depth` planes of `BytesPerRow` times `Rows` bytes, each allocated
        // on its own by AllocRaster, so the slices do not overlap. The
        // blitter is idle, and a blit needs the bitmap or a RastPort that
        // borrows it, which the exclusive borrow rules out until the slices go.
        unsafe {
            let bitmap = self.bitmap.as_ptr();
            let (depth, size) = ((*bitmap).Depth as usize, (*bitmap).BytesPerRow as usize * (*bitmap).Rows as usize);
            Some(core::array::from_fn(|index| if index < depth { core::slice::from_raw_parts_mut((*bitmap).Planes[index], size) } else { Default::default() }))
        }
    }

    /// `BytesPerRow`: how many bytes a row of each plane takes.
    pub fn bytes_per_row(&self) -> usize {
        // SAFETY: the guard keeps a valid standard bitmap, whose fields may be read.
        unsafe { (*self.bitmap.as_ptr()).BytesPerRow as usize }
    }

    /// Gives up the bitmap without freeing it. One from `AllocBitMap` is
    /// freed with the raw `FreeBitMap`; one from [`Library::InitBitMap`] by
    /// `FreeRaster` on each plane, with the width and height it was made
    /// with, and exec's `FreeVec` on the structure.
    pub fn into_raw(self) -> NonNull<t::BitMap> {
        let bitmap = self.bitmap;
        core::mem::forget(self);
        bitmap
    }
}

impl Drop for BitMap<'_> {
    fn drop(&mut self) {
        let base = self.gfx.as_raw();
        match self.owner {
            Owner::Other => {}
            // SAFETY: AllocBitMap returned this bitmap, nothing else frees it, and the blitter is idle.
            Owner::AllocBitMap => unsafe {
                WaitBlit(base);
                FreeBitMap(base, self.bitmap.as_ptr());
            },
            // SAFETY: InitBitMap below allocated the structure with AllocVec and every
            // non-NULL plane with AllocRaster at this size; the blitter is idle.
            Owner::InitBitMap { width, height } => unsafe {
                WaitBlit(base);
                for plane in (*self.bitmap.as_ptr()).Planes {
                    if !plane.is_null() {
                        FreeRaster(base, plane, width, height);
                    }
                }
                crate::exec::FreeVec(crate::exec_base(), self.bitmap.as_ptr().cast());
            },
        }
    }
}

/// A RastPort: where and how the drawing vectors draw. One made by
/// [`Library::InitRastPort`] draws into a [`BitMap`] and is freed when
/// dropped; one borrowed with [`RastPort::from_raw`] belongs to someone else,
/// such as an Intuition window.
///
/// A RastPort with no layer has nothing that clips. For such a RastPort every
/// drawing method first checks that all it would touch lies inside the
/// bitmap, and draws nothing and reports failure otherwise.
///
/// A RastPort with a layer is clipped by the layer. The vectors compute with
/// 16-bit coordinates, and the Autodocs do not say what happens when a
/// distance between two of them is too large for that arithmetic: in V47 a
/// `RectFill` across the whole range fills nothing, and a `Draw` between
/// opposite corners of -16384 to 16383 does not return. With a layer the
/// drawing methods therefore refuse coordinates outside -8192 to 8191, where
/// twice any distance still fits in 16 bits. The vectors add the layer's
/// position (`bounds.MinX`, `bounds.MinY`) and subtract its scroll offsets
/// (`Scroll_X`, `Scroll_Y`) before they clip, so the same limit is applied
/// to the coordinates after that translation.
///
/// A RastPort made by [`Library::InitRastPort`] has no font until
/// [`Library::SetFont`] gives it one. It keeps a pointer to that font, so
/// the font must outlive the RastPort: open it first. A borrowed RastPort
/// keeps the font it has.
pub struct RastPort<'a> {
    gfx: &'a Library,
    rp: NonNull<t::RastPort>,
    owned: bool,
    /// For a window's RastPort from `intuition::Window::rport`: the font the
    /// window had when it opened, set back when the guard goes. NULL otherwise.
    restore: *mut t::TextFont,
    /// True for a RastPort on the bitmap of a screen that is someone else's:
    /// pixels are read through it, never written.
    read_only: bool,
    /// Makes `'a` invariant, so a font set into the RastPort is borrowed for all of `'a`.
    borrows: PhantomData<core::cell::Cell<&'a ()>>,
}

impl<'a> RastPort<'a> {
    /// Borrows a RastPort obtained elsewhere, such as a window's `RPort`, so
    /// the drawing methods can be used on it. It is not freed when dropped.
    /// [`Library::SetFont`] refuses it: the font of a RastPort that belongs
    /// to someone else is set with the raw `SetFont`.
    ///
    /// # Safety
    /// At most one guard may exist for a RastPort at a time. Until the guard
    /// is dropped: `rp` must point to an initialised
    /// RastPort that nothing frees; its `Layer`, if not NULL, must be a live
    /// layer of `rp`'s bitmap; its `BitMap` must be valid, and with no layer
    /// must fit the limits [`BitMap::from_raw`] lists or not be a standard
    /// bitmap at all; `Font` must be an open font or NULL, and that font must
    /// stay open until the guard is dropped; `AreaPtrn` must be NULL or point
    /// to `1 << AreaPtSz` words (`1 << -AreaPtSz` times the bitmap depth for
    /// a negative size); `TmpRas`, `AreaInfo` and `GelsInfo` must be NULL or
    /// initialised and valid. A RastPort with no layer must not be drawn into
    /// by another task meanwhile.
    pub unsafe fn from_raw(gfx: &'a Library, rp: NonNull<t::RastPort>) -> Self {
        Self { gfx, rp, owned: false, restore: core::ptr::null_mut(), read_only: false, borrows: PhantomData }
    }

    /// The guard of a window's RastPort, whose font is `font` whenever no
    /// guard has set another.
    ///
    /// # Safety
    /// `rp` must be the `RPort` of a window that stays open while the guard
    /// lives, used by this task only, and `font` the open font that RastPort
    /// had when the window opened, or NULL.
    pub(crate) unsafe fn of_window(gfx: &'a Library, rp: NonNull<t::RastPort>, font: *mut t::TextFont) -> Self {
        let guard = Self { gfx, rp, owned: false, restore: font, read_only: false, borrows: PhantomData };
        // A guard that was forgotten may have left its font behind.
        guard.restore_font();
        guard
    }

    /// Gives a window's RastPort the window's own font back.
    fn restore_font(&self) {
        // SAFETY: the guard keeps the RastPort valid, and the window keeps its own font open.
        unsafe {
            if !self.restore.is_null() && (*self.rp.as_ptr()).Font != self.restore {
                SetFont(self.gfx.as_raw(), self.rp.as_ptr(), self.restore);
            }
        }
    }

    /// A RastPort of this guard's own on the bitmap a screen displays, for
    /// `intuition::Screen::rport`: no layer, so nothing is clipped to the
    /// screen's windows, and no font. `None` without memory, and for a
    /// standard bitmap larger than the blitter of this system handles.
    ///
    /// # Safety
    /// `bitmap` must be the bitmap of a screen that stays open for `'a`.
    pub(crate) unsafe fn of_screen(gfx: &'a Library, bitmap: NonNull<t::BitMap>, read_only: bool) -> Option<Self> {
        // SAFETY: the caller's.
        unsafe { gfx.blitter_takes(bitmap.as_ptr()) }?;
        let mut guard = gfx.new_rast_port(bitmap.as_ptr())?;
        guard.read_only = read_only;
        Some(guard)
    }

    /// True when drawing may touch every pixel from (`left`, `top`) to
    /// (`right`, `bottom`), by the rule the drawing methods use.
    pub(crate) fn takes(&self, left: i32, top: i32, right: i32, bottom: i32) -> bool {
        self.gfx.draws(self, left, top, right, bottom)
    }

    /// True when nothing can be drawn through this RastPort: it has no
    /// bitmap (see [`Library::InitRastPort`]), or its bitmap is that of a
    /// public screen. Text is still measured, and pixels of a bitmap read.
    pub fn is_read_only(&self) -> bool {
        // SAFETY: the guard keeps the RastPort valid.
        self.read_only || unsafe { (*self.rp.as_ptr()).BitMap.is_null() && (*self.rp.as_ptr()).Layer.is_null() }
    }

    /// The RastPort, for raw vector calls.
    pub fn as_raw(&self) -> NonNull<t::RastPort> { self.rp }

    /// Gives up the RastPort as it is: one from [`Library::InitRastPort`] is
    /// then freed with exec's `FreeVec`, and the font set into it must stay
    /// open for as long as it is used.
    pub fn into_raw(self) -> NonNull<t::RastPort> {
        self.restore_font();
        let rp = self.rp;
        core::mem::forget(self);
        rp
    }

    /// The pen position `Move`, `Draw` and `Text` leave (`cp_x`, `cp_y`).
    pub fn position(&self) -> (t::WORD, t::WORD) {
        // SAFETY: the guard keeps the RastPort valid.
        unsafe { ((*self.rp.as_ptr()).cp_x, (*self.rp.as_ptr()).cp_y) }
    }
}

impl Drop for RastPort<'_> {
    fn drop(&mut self) {
        self.restore_font();
        let rp = self.rp.as_ptr();
        if self.owned {
            // SAFETY: InitRastPort below allocated the structure with AllocVec; the
            // blitter may still read its patterns, so it is left to finish first.
            unsafe {
                WaitBlit(self.gfx.as_raw());
                crate::exec::FreeVec(crate::exec_base(), rp.cast());
            }
        }
    }
}

/// An open font, closed when dropped.
pub struct TextFont<'a> {
    gfx: &'a Library,
    font: NonNull<t::TextFont>,
}

impl<'a> TextFont<'a> {
    /// Wraps a font opened elsewhere, such as by diskfont.library's
    /// `OpenDiskFont`, which this value then owns.
    ///
    /// # Safety
    /// `font` must be an open font that nothing else closes for this opener.
    pub unsafe fn from_raw(gfx: &'a Library, font: NonNull<t::TextFont>) -> Self { Self { gfx, font } }

    /// The font, for raw vector calls.
    pub fn as_raw(&self) -> NonNull<t::TextFont> { self.font }

    /// The base of the library that closes the font, for `intuition::Window::set_font`.
    pub(crate) fn base(&self) -> Base { self.gfx.as_raw() }

    /// Gives up the font without closing it; close it with the raw `CloseFont`.
    pub fn into_raw(self) -> NonNull<t::TextFont> {
        let font = self.font;
        core::mem::forget(self);
        font
    }
}

impl Drop for TextFont<'_> {
    fn drop(&mut self) {
        // SAFETY: this value owns one opening of the font.
        unsafe { CloseFont(self.gfx.as_raw(), self.font.as_ptr()) };
    }
}

/// The longest font name with its NUL (`MAXFONTNAME` in `diskfont/diskfont.h`).
pub const MAXFONTNAME: usize = t::MAXFONTNAME as usize;

/// A font by name, size, style and flags, with the name held in the value:
/// what `TextAttr` says, copied from a font that may be closed or replaced
/// at any time. From [`FontAttr::default_font`] and
/// `intuition::Screen::rast_port_font`; an `intuition::TextAttr` is made
/// from a reference to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FontAttr {
    /// The name and its NUL, zero after it.
    name: [u8; MAXFONTNAME],
    /// `tf_YSize`: the font's height.
    pub ta_YSize: t::UWORD,
    /// `tf_Style`: `FSF_` style flags.
    pub ta_Style: t::UBYTE,
    /// `tf_Flags`: `FPF_` flags.
    pub ta_Flags: t::UBYTE,
}

impl FontAttr {
    /// The font's name, such as `topaz.font`.
    pub fn ta_Name(&self) -> &core::ffi::CStr {
        // The array always ends in a NUL; an empty name if it somehow did not.
        core::ffi::CStr::from_bytes_until_nul(&self.name).unwrap_or(c"")
    }

    /// The system default font by name, size, style and flags
    /// (`GfxBase->DefaultFont`): the fixed-width font a RastPort gets from
    /// `InitRastPort`, and the one GadTools shows a listview's rows in when
    /// it is given no other. Open it with [`Library::OpenFont`].
    ///
    /// The user can replace the default font at any time, and nothing keeps
    /// the font that was the default in memory, so the description is
    /// copied while task switching is forbidden and no pointer to the font
    /// is kept. `OpenFont` then finds the font of that name closest to that
    /// size: the same font unless it has been replaced and unloaded
    /// meanwhile. `None` when the font's name with its NUL is longer than
    /// the 32 bytes of `MAXFONTNAME`.
    ///
    /// ```no_run
    /// let gfx = amiga_sys::Graphics::open(37)?;
    /// let fixed = amiga_sys::graphics::FontAttr::default_font(&gfx).ok_or("no default font")?;
    /// let font = gfx.OpenFont(fixed.ta_Name(), fixed.ta_YSize, fixed.ta_Style, fixed.ta_Flags).ok_or("font gone")?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn default_font(gfx: &Library) -> Option<Self> {
        // SAFETY: the handle holds the open base, whose `DefaultFont` is an
        // open font whenever it is read with task switching forbidden.
        unsafe { Self::of(&raw const (*gfx.as_raw()).DefaultFont) }
    }


    /// Copies the description of the font `slot` points to, with task
    /// switching forbidden. `None` for NULL, for a font without a name, and
    /// for a name that with its NUL does not fit [`MAXFONTNAME`] bytes.
    ///
    /// # Safety
    /// `slot` must be readable, and what it holds whenever no other task
    /// runs must be NULL or an open font.
    pub(crate) unsafe fn of(slot: *const *mut t::TextFont) -> Option<Self> {
        let mut attr = Self { name: [0; MAXFONTNAME], ta_YSize: 0, ta_Style: 0, ta_Flags: 0 };
        // SAFETY: the caller's; an open font's node name is NULL or
        // NUL-terminated, and nothing can close the font while no other task runs.
        let whole = unsafe {
            crate::exec::Forbid(crate::exec_base());
            let font = slot.read();
            let text = if font.is_null() { core::ptr::null() } else { (*font).tf_Message.mn_Node.ln_Name.cast::<u8>() };
            let mut length = 0;
            while !text.is_null() && length < MAXFONTNAME - 1 && *text.add(length) != 0 {
                attr.name[length] = *text.add(length);
                length += 1;
            }
            let whole = !text.is_null() && *text.add(length) == 0;
            if whole {
                (attr.ta_YSize, attr.ta_Style, attr.ta_Flags) = ((*font).tf_YSize, (*font).tf_Style, (*font).tf_Flags);
            }
            crate::exec::Permit(crate::exec_base());
            whole
        };
        whole.then_some(attr)
    }
}

/// A region: a set of rectangles. Disposed of when dropped.
///
/// In graphics.library V40 and older a rectangle operation that runs out of
/// memory may leave the region "in an inconsistent state", and the Autodocs
/// do not say what that state is. Such a region is poisoned (see
/// [`Region::is_poisoned`]): every later method refuses it, and it is leaked
/// instead of disposed of when dropped, since `DisposeRegion` would walk it.
pub struct Region<'a> {
    gfx: &'a Library,
    region: NonNull<t::Region>,
    poisoned: bool,
}

impl<'a> Region<'a> {
    /// Wraps a region obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `region` must be a region from `NewRegion` that nothing else uses or
    /// disposes of; in particular it must not be installed in a layer.
    pub unsafe fn from_raw(gfx: &'a Library, region: NonNull<t::Region>) -> Self { Self { gfx, region, poisoned: false } }

    /// The region, for raw vector calls.
    pub fn as_raw(&self) -> NonNull<t::Region> { self.region }

    /// True once a rectangle operation has failed in graphics.library V40
    /// or older: the region's rectangles can then no longer be trusted, no
    /// method changes or reads them, and dropping the guard leaks them.
    pub fn is_poisoned(&self) -> bool { self.poisoned }

    /// Notes the result of a rectangle operation, which V40 and older may
    /// have left half done when it failed.
    fn settle(&mut self, done: bool) -> bool {
        self.poisoned |= !done && self.gfx.version() <= 40;
        done
    }

    /// Gives up the region without disposing of it; use the raw
    /// `DisposeRegion`, but not on a poisoned region.
    pub fn into_raw(self) -> NonNull<t::Region> {
        let region = self.region;
        core::mem::forget(self);
        region
    }

    /// A rectangle that holds the whole region (its `bounds` field); the
    /// system does not always shrink it to the smallest when part of the
    /// region is removed. Meaningless while the region is empty or poisoned.
    pub fn bounds(&self) -> t::Rectangle {
        // SAFETY: the guard owns a valid region.
        unsafe { (*self.region.as_ptr()).bounds }
    }

    /// True when the region has no rectangles. Meaningless once it is poisoned.
    pub fn is_empty(&self) -> bool {
        // SAFETY: the guard owns a valid region.
        unsafe { (*self.region.as_ptr()).RegionRectangle.is_null() }
    }
}

impl Drop for Region<'_> {
    fn drop(&mut self) {
        if !self.poisoned {
            // SAFETY: NewRegion returned this region, nothing else disposes of it, and
            // no operation has failed on it where failure can damage its list.
            unsafe { DisposeRegion(self.gfx.as_raw(), self.region.as_ptr()) };
        }
    }
}

/// One bitplane of chip memory from [`Library::AllocRaster`], freed when
/// dropped. Its contents are whatever the system left there.
pub struct Raster<'a> {
    gfx: &'a Library,
    plane: NonNull<t::UBYTE>,
    width: t::UWORD,
    height: t::UWORD,
}

impl Raster<'_> {
    /// The first byte of the plane.
    pub fn as_ptr(&self) -> t::PLANEPTR { self.plane.as_ptr() }

    /// The size of the plane in bytes (the NDK's `RASSIZE`).
    pub fn len(&self) -> usize { self.height as usize * (((self.width as usize + 15) >> 3) & 0xFFFE) }

    /// Always false: an empty plane is never allocated.
    pub fn is_empty(&self) -> bool { false }

    /// Gives up the plane without freeing it; free it with the raw
    /// `FreeRaster` and the width and height it was allocated with.
    pub fn into_raw(self) -> t::PLANEPTR {
        let plane = self.plane.as_ptr();
        core::mem::forget(self);
        plane
    }
}

impl Drop for Raster<'_> {
    fn drop(&mut self) {
        // SAFETY: AllocRaster returned this plane for this width and height. Only
        // unsafe code can have given it to the blitter, and that code answers for WaitBlit.
        unsafe { FreeRaster(self.gfx.as_raw(), self.plane.as_ptr(), self.width, self.height) };
    }
}

/// A colour table. One made by [`Library::GetColorMap`] is freed when dropped.
pub struct ColorMap<'a> {
    gfx: &'a Library,
    cm: NonNull<t::ColorMap>,
    owned: bool,
}

impl<'a> ColorMap<'a> {
    /// Wraps a colour map obtained elsewhere, such as a screen's
    /// `ViewPort.ColorMap`. With `owned` it is freed with `FreeColorMap`
    /// when dropped.
    ///
    /// # Safety
    /// `cm` must be a colour map `GetColorMap` allocated, which stays
    /// allocated while the guard is used. With `owned`, nothing else may
    /// free it and no ViewPort may still point to it when it is dropped.
    pub unsafe fn from_raw(gfx: &'a Library, cm: NonNull<t::ColorMap>, owned: bool) -> Self { Self { gfx, cm, owned } }

    /// The colour map, for raw vector calls.
    pub fn as_raw(&self) -> NonNull<t::ColorMap> { self.cm }

    /// Gives up the colour map without freeing it; free it with the raw `FreeColorMap`.
    pub fn into_raw(self) -> NonNull<t::ColorMap> {
        let cm = self.cm;
        core::mem::forget(self);
        cm
    }

    /// The number of colours it holds (`Count`).
    pub fn len(&self) -> usize {
        // SAFETY: the guard keeps the colour map valid.
        unsafe { (*self.cm.as_ptr()).Count as usize }
    }

    /// True when it holds no colours.
    pub fn is_empty(&self) -> bool { self.len() == 0 }
}

impl Drop for ColorMap<'_> {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: GetColorMap returned this colour map and nothing else frees it.
            unsafe { FreeColorMap(self.gfx.as_raw(), self.cm.as_ptr()) };
        }
    }
}

/// A palette entry obtained from a [`ColorMap`], released when dropped.
pub struct Pen<'a> {
    gfx: &'a Library,
    cm: NonNull<t::ColorMap>,
    pen: t::ULONG,
}

impl Pen<'_> {
    /// The pen number, for `SetAPen` and the like.
    pub fn number(&self) -> t::ULONG { self.pen }

    /// Gives up the pen without releasing it; release it with the raw `ReleasePen`.
    pub fn into_raw(self) -> t::ULONG {
        let pen = self.pen;
        core::mem::forget(self);
        pen
    }
}

impl Drop for Pen<'_> {
    fn drop(&mut self) {
        // SAFETY: the pen was obtained from this colour map, which its guard keeps
        // valid for the pen's lifetime, and is released once.
        unsafe { ReleasePen(self.gfx.as_raw(), self.cm.as_ptr(), self.pen) };
    }
}

/// How close a colour [`V39::ObtainBestPenA`] returns must be (`OBP_Precision`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Precision {
    /// `PRECISION_EXACT`
    Exact = t::PRECISION_EXACT,
    /// `PRECISION_IMAGE`, the default of the vector.
    Image = t::PRECISION_IMAGE as i32,
    /// `PRECISION_ICON`
    Icon = t::PRECISION_ICON as i32,
    /// `PRECISION_GUI`
    Gui = t::PRECISION_GUI as i32,
}

mod sealed {
    pub trait Sealed {}
}

/// A structure [`Library::GetDisplayInfoData`] can fill: `DisplayInfo`,
/// `DimensionInfo`, `MonitorInfo` or `NameInfo` from `graphics/displayinfo.h`.
pub trait DisplayData: sealed::Sealed + Copy {
    /// The `DTAG_` number that selects this structure.
    const TAG: t::ULONG;
}

macro_rules! display_data {
    ($($data:ident: $tag:ident),*) => {$(
        impl sealed::Sealed for t::$data {}
        impl DisplayData for t::$data {
            const TAG: t::ULONG = t::$tag;
        }
    )*};
}
display_data!(DisplayInfo: DTAG_DISP, DimensionInfo: DTAG_DIMS, MonitorInfo: DTAG_MNTR, NameInfo: DTAG_NAME);

/// True for a rectangle that holds at least one pixel.
fn holds_pixels(rectangle: &t::Rectangle) -> bool {
    rectangle.MinX <= rectangle.MaxX && rectangle.MinY <= rectangle.MaxY
}

impl Library {
    /// True when the blitter handles more than 992 by 1024 pixels at once
    /// (`GFXF_BIG_BLITS`: an ECS or AGA Agnus).
    fn big_blits(&self) -> bool {
        // SAFETY: the handle holds the open base.
        unsafe { (*self.as_raw()).ChipRevBits0 as u32 & t::GFXF_BIG_BLITS != 0 }
    }

    /// True when a bitmap of this size can be made and then used whole by
    /// every blitter operation of this system.
    fn bitmap_size_ok(&self, width: t::ULONG, height: t::ULONG, depth: t::ULONG) -> bool {
        let (widest, tallest) = if self.big_blits() { (32752, 32767) } else { (992, 1024) };
        (1..=widest).contains(&width) && (1..=tallest).contains(&height) && (1..=8).contains(&depth)
    }

    /// True when a blit of this size is one the blitter of this system can do.
    fn blit_size_ok(&self, width: t::WORD, height: t::WORD) -> bool {
        width >= 1 && height >= 1 && (self.big_blits() || (width <= 992 && height <= 1024))
    }

    /// The width and height of a bitmap in pixels.
    ///
    /// # Safety
    /// `bitmap` must be valid; before V39 it must be a standard bitmap.
    unsafe fn extent(&self, bitmap: *const t::BitMap) -> (i32, i32) {
        // SAFETY: the caller's.
        unsafe {
            if self.version() >= 39 {
                (GetBitMapAttr(self.as_raw(), bitmap, t::BMA_WIDTH) as i32, GetBitMapAttr(self.as_raw(), bitmap, t::BMA_HEIGHT) as i32)
            } else {
                ((*bitmap).BytesPerRow as i32 * 8, (*bitmap).Rows as i32)
            }
        }
    }

    /// True when the rectangle lies inside a bitmap.
    fn inside_bitmap(&self, bitmap: &BitMap<'_>, x: t::WORD, y: t::WORD, width: t::WORD, height: t::WORD) -> bool {
        // SAFETY: the guard keeps a valid standard bitmap.
        let (wide, tall) = unsafe { self.extent(bitmap.bitmap.as_ptr()) };
        x >= 0 && y >= 0 && x as i32 + width as i32 <= wide && y as i32 + height as i32 <= tall
    }

    /// True when drawing may touch every pixel from (`left`, `top`) to
    /// (`right`, `bottom`): with a layer, which clips, when the coordinates
    /// are within -8192 to 8191, so that twice any distance fits in 16 bits,
    /// both as given and as the vectors translate them (plus the layer's
    /// `bounds.MinX`/`MinY`, minus its `Scroll_X`/`Scroll_Y`); inside the
    /// bitmap without one.
    fn inside(&self, rp: &RastPort<'_>, left: i32, top: i32, right: i32, bottom: i32) -> bool {
        // SAFETY: the guard keeps the RastPort, its layer and its bitmap valid.
        unsafe {
            let raw = rp.rp.as_ptr();
            let layer = (*raw).Layer;
            if !layer.is_null() {
                let (dx, dy) = ((*layer).bounds.MinX as i32 - (*layer).Scroll_X as i32, (*layer).bounds.MinY as i32 - (*layer).Scroll_Y as i32);
                let fits = |low: i32, high: i32, by: i32| low.min(low + by) >= -8192 && high.max(high + by) <= 8191;
                return fits(left, right, dx) && fits(top, bottom, dy);
            }
            let bitmap = (*raw).BitMap;
            if bitmap.is_null() {
                return false;
            }
            let (wide, tall) = self.extent(bitmap);
            left >= 0 && top >= 0 && right < wide && bottom < tall
        }
    }

    /// True when drawing may change every pixel from (`left`, `top`) to
    /// (`right`, `bottom`): [`Library::inside`], and the RastPort is not one
    /// that only reads.
    fn draws(&self, rp: &RastPort<'_>, left: i32, top: i32, right: i32, bottom: i32) -> bool {
        !rp.read_only && self.inside(rp, left, top, right, bottom)
    }

    /// Whether the blitter vectors can be given all of a bitmap:
    /// `Some(true)` for a standard bitmap of 1 to 8 planes within the limits
    /// [`BitMap::from_raw`] lists, `Some(false)` for one that is not a
    /// standard bitmap (a graphics card's), `None` for a standard one beyond
    /// the limits.
    ///
    /// # Safety
    /// `bitmap` must be valid; before V39 it must be a standard bitmap.
    unsafe fn blitter_takes(&self, bitmap: *const t::BitMap) -> Option<bool> {
        // SAFETY: the caller's; a standard bitmap's fields may be read.
        unsafe {
            let flags = if self.version() >= 39 { GetBitMapAttr(self.as_raw(), bitmap, t::BMA_FLAGS) } else { t::BMF_STANDARD };
            if flags & t::BMF_STANDARD == 0 {
                return Some(false);
            }
            let (row, rows, planes) = ((*bitmap).BytesPerRow as u32, (*bitmap).Rows as u32, (*bitmap).Depth as u32);
            let (wide, tall) = self.extent(bitmap);
            let fits = if self.big_blits() { row <= 4095 && (flags & t::BMF_INTERLEAVED == 0 || rows * planes <= 32768) } else { wide <= 992 && tall <= 1024 };
            (fits && (1..=8).contains(&planes)).then_some(true)
        }
    }

    /// A RastPort of the guard's own, set up by `InitRastPort`, on `bitmap`
    /// or on none for NULL. `None` without memory.
    fn new_rast_port<'a>(&'a self, bitmap: *mut t::BitMap) -> Option<RastPort<'a>> {
        let size = core::mem::size_of::<t::RastPort>() as t::ULONG;
        // SAFETY: AllocVec accepts any size and requirements.
        let memory = unsafe { crate::exec::AllocVec(crate::exec_base(), size, t::MEMF_PUBLIC | t::MEMF_CLEAR) };
        let rp = NonNull::new(memory.cast::<t::RastPort>())?;
        // SAFETY: the structure is allocated; the caller keeps the bitmap
        // valid for the guard's lifetime. The default font is not held open
        // for this RastPort, so its pointer is not kept.
        unsafe {
            InitRastPort(self.as_raw(), rp.as_ptr());
            (*rp.as_ptr()).BitMap = bitmap;
            (*rp.as_ptr()).Font = core::ptr::null_mut();
        }
        Some(RastPort { gfx: self, rp, owned: true, restore: core::ptr::null_mut(), read_only: false, borrows: PhantomData })
    }

    /// True when the RastPort has a font and the pixel length of `text` in
    /// it cannot overflow the 16-bit arithmetic of the text vectors.
    fn measurable(&self, rp: &RastPort<'_>, text: &[u8]) -> bool {
        // SAFETY: the guard keeps the RastPort valid and its font open.
        unsafe {
            let raw = rp.rp.as_ptr();
            let font = (*raw).Font;
            if font.is_null() || text.len() > i16::MAX as usize {
                return false;
            }
            let mut largest = MaybeUninit::<t::TextExtent>::zeroed();
            FontExtent(self.as_raw(), font, largest.as_mut_ptr());
            let largest = largest.assume_init();
            let cell = (largest.te_Extent.MaxX as i64 - largest.te_Extent.MinX as i64).abs() + 1;
            let advance = cell.max((largest.te_Width as i16 as i64).abs()) + ((*raw).TxSpacing as i64).abs() + (*font).tf_BoldSmear as i64;
            // The last term covers the slant of an algorithmic italic and the first glyph's kerning.
            text.len() as i64 * advance + cell + (*font).tf_YSize as i64 <= i16::MAX as i64
        }
    }

    /// The rectangle of a scroll, if it may be done: ordered, inside the
    /// bitmap of a RastPort without a layer or cut down to the layer of one
    /// with, and wider and taller than the distances.
    fn scroll(&self, rp: &RastPort<'_>, dx: t::WORD, dy: t::WORD, xMin: t::WORD, yMin: t::WORD, xMax: t::WORD, yMax: t::WORD) -> Option<[t::WORD; 4]> {
        if xMin > xMax || yMin > yMax || !self.draws(rp, xMin as i32, yMin as i32, xMax as i32, yMax as i32) {
            return None;
        }
        // SAFETY: the guard keeps the RastPort and its layer valid.
        let (xMin, yMin, xMax, yMax) = unsafe {
            let layer = (*rp.rp.as_ptr()).Layer;
            if layer.is_null() {
                (xMin, yMin, xMax, yMax)
            } else {
                let (wide, tall) = if (*layer).SuperBitMap.is_null() {
                    let bounds = (*layer).bounds;
                    (bounds.MaxX as i32 - bounds.MinX as i32 + 1, bounds.MaxY as i32 - bounds.MinY as i32 + 1)
                } else {
                    self.extent((*layer).SuperBitMap)
                };
                (xMin.max(0), yMin.max(0), (xMax as i32).min(wide - 1) as t::WORD, (yMax as i32).min(tall - 1) as t::WORD)
            }
        };
        let (wide, tall) = (xMax as i32 - xMin as i32 + 1, yMax as i32 - yMin as i32 + 1);
        ((dx as i32).abs() < wide && (dy as i32).abs() < tall).then_some([xMin, yMin, xMax, yMax])
    }

    /// True when a blit of this size from this place may be done.
    fn blit_source_ok(&self, rp: &RastPort<'_>, x: t::WORD, y: t::WORD, width: t::WORD, height: t::WORD) -> bool {
        let (right, bottom) = (x as i32 + width as i32 - 1, y as i32 + height as i32 - 1);
        self.blit_size_ok(width, height) && right <= i16::MAX as i32 && bottom <= i16::MAX as i32 && self.inside(rp, x as i32, y as i32, right, bottom)
    }

    /// True when a blit of this size to this place may be done.
    fn blit_target_ok(&self, rp: &RastPort<'_>, x: t::WORD, y: t::WORD, width: t::WORD, height: t::WORD) -> bool {
        !rp.read_only && self.blit_source_ok(rp, x, y, width, height)
    }

    /// Makes a bitmap for V37 systems, where [`V39::AllocBitMap`] does not
    /// exist: a `BitMap` structure set up by `InitBitMap` with `depth` planes
    /// from `AllocRaster`, all cleared. Everything is freed when the result
    /// is dropped.
    ///
    /// `None` when memory is short, when `depth` is not 1 to 8, or when the
    /// size is zero or more than the blitter handles: 992 by 1024 pixels on
    /// the original chip set, 32752 by 32767 with ECS or AGA.
    ///
    /// ```no_run
    /// let gfx = amiga_sys::Graphics::open(37)?;
    /// let font = gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz")?;
    /// let bitmap = gfx.InitBitMap(2, 320, 200).ok_or("no chip memory")?;
    /// let rp = gfx.InitRastPort(&bitmap).ok_or("no memory")?;
    /// gfx.SetAPen(&rp, 3);
    /// gfx.RectFill(&rp, 10, 10, 100, 50);
    /// gfx.SetFont(&rp, &font);
    /// gfx.Move(&rp, 12, 30);
    /// gfx.Text(&rp, b"off screen");
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn InitBitMap(&self, depth: t::BYTE, width: t::UWORD, height: t::UWORD) -> Option<BitMap<'_>> {
        if depth < 1 || !self.bitmap_size_ok(width as t::ULONG, height as t::ULONG, depth as t::ULONG) {
            return None;
        }
        let size = core::mem::size_of::<t::BitMap>() as t::ULONG;
        // SAFETY: AllocVec accepts any size and requirements.
        let memory = unsafe { crate::exec::AllocVec(crate::exec_base(), size, t::MEMF_PUBLIC | t::MEMF_CLEAR) };
        let bitmap = NonNull::new(memory.cast::<t::BitMap>())?;
        // SAFETY: the structure is allocated and cleared; depth, width and height are in range.
        unsafe { InitBitMap(self.as_raw(), bitmap.as_ptr(), depth, width as t::WORD, height as t::WORD) };
        // From here the guard frees the planes allocated so far if one fails.
        let guard = BitMap { gfx: self, bitmap, owner: Owner::InitBitMap { width, height }, read_only: false };
        let bytes = (height as usize * (((width as usize + 15) >> 3) & 0xFFFE)) as t::ULONG;
        for plane in 0..depth as usize {
            // SAFETY: the size is not zero.
            let raster = unsafe { AllocRaster(self.as_raw(), width, height) };
            if raster.is_null() {
                return None;
            }
            // SAFETY: the plane is `bytes` long, even, in chip memory; bit 0 of the flags waits for the blitter.
            unsafe {
                BltClear(self.as_raw(), raster, bytes, 1);
                (*bitmap.as_ptr()).Planes[plane] = raster;
            }
        }
        Some(guard)
    }

    /// Copies or combines a rectangle between two bitmaps, or within one
    /// (`BltBitMap`). `minterm` is the blitter logic function (0xC0 copies)
    /// and `mask` selects the planes. Overlapping areas of one bitmap are
    /// handled; the vector allocates the row buffer it needs for that.
    /// Returns the number of planes involved.
    ///
    /// `None`, with nothing done, when either rectangle is not wholly inside
    /// its bitmap or the size is less than 1 or more than the blitter
    /// handles (992 by 1024 on the original chip set).
    pub fn BltBitMap(&self, srcBitMap: &BitMap<'_>, xSrc: t::WORD, ySrc: t::WORD, destBitMap: &BitMap<'_>, xDest: t::WORD, yDest: t::WORD, xSize: t::WORD, ySize: t::WORD, minterm: t::UBYTE, mask: t::UBYTE) -> Option<t::LONG> {
        if destBitMap.read_only || !self.blit_size_ok(xSize, ySize) || !self.inside_bitmap(srcBitMap, xSrc, ySrc, xSize, ySize) || !self.inside_bitmap(destBitMap, xDest, yDest, xSize, ySize) {
            return None;
        }
        // SAFETY: both rectangles lie inside valid planar bitmaps; a NULL
        // `tempA` makes the vector allocate its own row buffer.
        Some(unsafe { BltBitMap(self.as_raw(), srcBitMap.bitmap.as_ptr(), xSrc, ySrc, destBitMap.bitmap.as_ptr(), xDest, yDest, xSize, ySize, minterm, mask, core::ptr::null_mut()) })
    }

    /// Makes a RastPort that draws into `bitmap` (`InitRastPort`): all pen
    /// bits set on pen 0, `JAM2`, no layer, and no font. The vector sets the
    /// system default font without opening it, so nothing keeps that font in
    /// memory; this method takes it out again, and the text methods refuse
    /// the RastPort until [`Library::SetFont`] has given it a font. `None`
    /// when memory is short. The bitmap is borrowed until the RastPort is
    /// dropped.
    ///
    /// With `None` the RastPort has no bitmap, as `InitRastPort` leaves it
    /// in C: a RastPort to measure text with. `SetFont` gives it a font,
    /// which it borrows for as long as it exists, and `TextLength`,
    /// `TextExtent` and `TextFit` measure in that font; every method that
    /// would draw or read pixels refuses it.
    ///
    /// ```no_run
    /// let gfx = amiga_sys::Graphics::open(37)?;
    /// let font = gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz")?;
    /// let ruler = gfx.InitRastPort(None).ok_or("no memory")?;
    /// gfx.SetFont(&ruler, &font);
    /// assert_eq!(gfx.TextLength(&ruler, b"8 pixels a letter"), Some(17 * 8));
    /// assert!(!gfx.Text(&ruler, b"nowhere to draw"));
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    ///
    /// ```no_run
    /// let gfx = amiga_sys::Graphics::open(37)?;
    /// let font = gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz")?;
    /// let bitmap = gfx.InitBitMap(1, 64, 16).ok_or("no chip memory")?;
    /// let rp = gfx.InitRastPort(&bitmap).ok_or("no memory")?;
    /// gfx.SetFont(&rp, &font);
    /// gfx.Move(&rp, 0, 8);
    /// assert!(gfx.Text(&rp, b"8 chars!"));
    /// assert!(!gfx.Text(&rp, b"no room for more"));
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn InitRastPort<'a, 'b: 'a>(&'a self, bitmap: impl Into<Option<&'a BitMap<'b>>>) -> Option<RastPort<'a>> {
        let bitmap = bitmap.into();
        let mut guard = self.new_rast_port(bitmap.map_or(core::ptr::null_mut(), |bitmap| bitmap.bitmap.as_ptr()))?;
        guard.read_only = bitmap.is_some_and(|bitmap| bitmap.read_only);
        Some(guard)
    }

    /// Sets the primary pen (`SetAPen`).
    pub fn SetAPen(&self, rp: &RastPort<'_>, pen: t::UBYTE) {
        // SAFETY: the guard keeps the RastPort valid; any pen number is accepted.
        unsafe { SetAPen(self.as_raw(), rp.rp.as_ptr(), pen) };
    }

    /// Sets the secondary pen (`SetBPen`).
    pub fn SetBPen(&self, rp: &RastPort<'_>, pen: t::UBYTE) {
        // SAFETY: the guard keeps the RastPort valid; any pen number is accepted.
        unsafe { SetBPen(self.as_raw(), rp.rp.as_ptr(), pen) };
    }

    /// Sets the drawing mode (`SetDrMd`): `JAM1`, `JAM2`, `COMPLEMENT`, `INVERSVID`.
    pub fn SetDrMd(&self, rp: &RastPort<'_>, drawMode: t::UBYTE) {
        // SAFETY: the guard keeps the RastPort valid; any mode is accepted.
        unsafe { SetDrMd(self.as_raw(), rp.rp.as_ptr(), drawMode) };
    }

    /// Moves the pen position (`Move`).
    pub fn Move(&self, rp: &RastPort<'_>, x: t::WORD, y: t::WORD) {
        // SAFETY: the guard keeps the RastPort valid; Move only stores the position.
        unsafe { Move(self.as_raw(), rp.rp.as_ptr(), x, y) };
    }

    /// Draws a line from the pen position to (`x`, `y`) (`Draw`). False,
    /// with nothing drawn, when the RastPort has no layer and either end is
    /// outside its bitmap.
    pub fn Draw(&self, rp: &RastPort<'_>, x: t::WORD, y: t::WORD) -> bool {
        let (from_x, from_y) = rp.position();
        let ok = self.draws(rp, from_x.min(x) as i32, from_y.min(y) as i32, from_x.max(x) as i32, from_y.max(y) as i32);
        if ok {
            // SAFETY: the guard keeps the RastPort valid and the line is clipped or inside the bitmap.
            unsafe { Draw(self.as_raw(), rp.rp.as_ptr(), x, y) };
        }
        ok
    }

    /// Fills a rectangle with the primary pen, drawing mode and area pattern
    /// (`RectFill`). False, with nothing drawn, when a maximum is less than
    /// its minimum, or the RastPort has no layer and the rectangle is not
    /// wholly inside its bitmap.
    pub fn RectFill(&self, rp: &RastPort<'_>, xMin: t::WORD, yMin: t::WORD, xMax: t::WORD, yMax: t::WORD) -> bool {
        let ok = xMin <= xMax && yMin <= yMax && self.draws(rp, xMin as i32, yMin as i32, xMax as i32, yMax as i32);
        if ok {
            // SAFETY: the guard keeps the RastPort valid; the rectangle is ordered, and clipped or inside the bitmap.
            unsafe { RectFill(self.as_raw(), rp.rp.as_ptr(), xMin, yMin, xMax, yMax) };
        }
        ok
    }

    /// Sets the whole drawing area to one pen (`SetRast`). Nothing is done
    /// for a RastPort without a bitmap, or with a layer placed or scrolled
    /// beyond the coordinates the drawing methods accept.
    pub fn SetRast(&self, rp: &RastPort<'_>, pen: t::UBYTE) {
        if self.draws(rp, 0, 0, 0, 0) {
            // SAFETY: the guard keeps the RastPort valid and it has a bitmap.
            unsafe { SetRast(self.as_raw(), rp.rp.as_ptr(), pen) };
        }
    }

    /// Sets one pixel to the primary pen (`WritePixel`). False when the
    /// point is outside the RastPort.
    pub fn WritePixel(&self, rp: &RastPort<'_>, x: t::WORD, y: t::WORD) -> bool {
        // SAFETY: the guard keeps the RastPort valid and the point is clipped or inside the bitmap.
        self.draws(rp, x as i32, y as i32, x as i32, y as i32) && unsafe { WritePixel(self.as_raw(), rp.rp.as_ptr(), x, y) } == 0
    }

    /// The pen number of one pixel (`ReadPixel`). `None` when the point is
    /// outside the RastPort or cannot be read.
    pub fn ReadPixel(&self, rp: &RastPort<'_>, x: t::WORD, y: t::WORD) -> Option<t::ULONG> {
        if !self.inside(rp, x as i32, y as i32, x as i32, y as i32) {
            return None;
        }
        // SAFETY: the guard keeps the RastPort valid and the point is clipped or inside the bitmap.
        let pen = unsafe { ReadPixel(self.as_raw(), rp.rp.as_ptr(), x, y) };
        (pen != u32::MAX).then_some(pen)
    }

    /// Writes characters at the pen position, which is on the baseline, and
    /// advances it (`Text`). The bytes are characters of the font, not UTF-8.
    ///
    /// False, with nothing drawn, when the RastPort has no font, when the
    /// text is so long that its pixel length could exceed 32767, when the
    /// RastPort has no layer and the text would not lie wholly inside its
    /// bitmap, or when it only reads ([`RastPort::is_read_only`]), as every
    /// drawing method refuses such a RastPort.
    pub fn Text(&self, rp: &RastPort<'_>, text: &[u8]) -> bool {
        let Some(extent) = self.TextExtent(rp, text) else { return false };
        if text.is_empty() {
            return true;
        }
        let (x, y) = rp.position();
        // SAFETY: `measurable` found a font.
        let varies = unsafe {
            let font = (*rp.rp.as_ptr()).Font;
            (*font).tf_Flags as u32 & t::FPF_PROPORTIONAL != 0 || !(*font).tf_CharSpace.is_null() || !(*font).tf_CharKern.is_null()
        };
        // Before V47 TextExtent is off by one for fonts that are not fixed width: any
        // font flagged proportional or with a spacing or kerning table, whatever its
        // flags say. The Autodoc does not say which way, so a pixel is allowed on each side.
        let margin = (varies && self.version() < 47) as i32;
        let area = extent.te_Extent;
        if !self.draws(rp, x as i32 + area.MinX as i32 - margin, y as i32 + area.MinY as i32, x as i32 + area.MaxX as i32 + margin, y as i32 + area.MaxY as i32) {
            return false;
        }
        // SAFETY: the guard keeps the RastPort and its font valid, the bytes are readable
        // for their length, and the text is clipped or inside the bitmap.
        unsafe { Text(self.as_raw(), rp.rp.as_ptr(), text.as_ptr(), text.len() as t::UWORD) };
        true
    }

    /// How many pixels `Text` would advance the pen for these characters
    /// (`TextLength`). `None` when the RastPort has no font or the text is
    /// so long that its pixel length could exceed 32767.
    pub fn TextLength(&self, rp: &RastPort<'_>, text: &[u8]) -> Option<t::WORD> {
        // SAFETY: the guard keeps the RastPort and its font valid and the bytes are readable for their length.
        self.measurable(rp, text).then(|| unsafe { TextLength(self.as_raw(), rp.rp.as_ptr(), text.as_ptr(), text.len() as t::UWORD) })
    }

    /// The rectangle, relative to the pen position, that `Text` would draw
    /// these characters into (`TextExtent`). `None` when the RastPort has no
    /// font or the text is so long that its pixel length could exceed 32767.
    /// Before V47 the result is off by one pixel for a font that is not
    /// fixed width.
    pub fn TextExtent(&self, rp: &RastPort<'_>, text: &[u8]) -> Option<t::TextExtent> {
        if !self.measurable(rp, text) {
            return None;
        }
        let mut extent = MaybeUninit::<t::TextExtent>::zeroed();
        // SAFETY: the guard keeps the RastPort and its font valid, the bytes are readable
        // for their length, and the vector fills the structure, for which zero is valid.
        unsafe {
            TextExtent(self.as_raw(), rp.rp.as_ptr(), text.as_ptr(), text.len() as t::WORD, extent.as_mut_ptr());
            Some(extent.assume_init())
        }
    }

    /// How many of these characters fit a space, and the extent of those
    /// that do (`TextFit`). The space is `constrainingBitWidth` by
    /// `constrainingBitHeight` pixels, each 0 to 32767, and inside
    /// `constrainingExtent` if one is given. `strDirection` is 1 to count
    /// from the first character, or -1 to count from the last towards the
    /// first (the vector is then given the address of the last character).
    ///
    /// `None` for another direction, a width or height above 32767, a
    /// RastPort without a font, and a text so long that its pixel length
    /// could exceed 32767. The count is zero and the extent empty when
    /// nothing fits, and also, as the Autodoc notes, when the constraining
    /// extent does not include x = 0 or the RastPort's `TxSpacing` reverses
    /// the text. Graphics V37 returns one character too few for a
    /// proportional font; the Autodoc's remedy is a width one pixel larger.
    /// What counts as inside a constraining extent the Autodoc does not
    /// say, and the versions differ: for 8-pixel characters and an extent
    /// of one text line reaching x = 23, Kickstart 3.2 counted two, and
    /// 2.04 and 3.0 none. The width and height alone behave alike everywhere.
    ///
    /// ```no_run
    /// let gfx = amiga_sys::Graphics::open(37)?;
    /// let font = gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz")?;
    /// let ruler = gfx.InitRastPort(None).ok_or("no memory")?;
    /// gfx.SetFont(&ruler, &font);
    /// let (fits, extent) = gfx.TextFit(&ruler, b"cut to a column", None, 1, 60, 8).ok_or("not measured")?;
    /// assert_eq!((fits, extent.te_Width), (7, 56));
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn TextFit(&self, rp: &RastPort<'_>, string: &[u8], constrainingExtent: Option<&t::TextExtent>, strDirection: t::WORD, constrainingBitWidth: t::UWORD, constrainingBitHeight: t::UWORD) -> Option<(t::ULONG, t::TextExtent)> {
        if !matches!(strDirection, 1 | -1) || constrainingBitWidth > i16::MAX as u16 || constrainingBitHeight > i16::MAX as u16 || !self.measurable(rp, string) {
            return None;
        }
        let mut extent = MaybeUninit::<t::TextExtent>::zeroed();
        let Some(last) = string.len().checked_sub(1) else {
            // SAFETY: zero is valid for the structure.
            return Some((0, unsafe { extent.assume_init() }));
        };
        let from = if strDirection == 1 { string.as_ptr() } else { string[last..].as_ptr() };
        let within = constrainingExtent.map_or(core::ptr::null(), core::ptr::from_ref);
        // SAFETY: the guard keeps the RastPort and its font valid; the bytes
        // are readable for their length, forwards from the first or
        // backwards from the last; the vector fills the first structure, for
        // which zero is valid, and only reads the second, which may be NULL.
        unsafe {
            let fits = TextFit(self.as_raw(), rp.rp.as_ptr(), from.cast(), string.len() as t::UWORD, extent.as_mut_ptr(), within, strDirection, constrainingBitWidth, constrainingBitHeight);
            Some((fits, extent.assume_init()))
        }
    }

    /// Reads a rectangle of pixels into an array of pen numbers, one byte a
    /// pixel (`ReadPixelArray8`), and returns the number of pixels asked for.
    ///
    /// Each row of the array takes the rectangle's width rounded up to a
    /// multiple of 16 bytes, "READPIXELARRAY8 MAY STORE MORE DATA THAN YOU
    /// ASKED FOR": the pen of the pixel at (`xstart + column`, `ystart +
    /// row`) is `array[row * rounded + column]`, and the bytes of a row past
    /// the width are not meaningful.
    ///
    /// `temprp` is the scratch RastPort the vector copies each row into: one
    /// from [`Library::InitRastPort`] on a bitmap of the program's own, at
    /// least the rounded width wide and as deep as the bitmap read from.
    /// Its contents are destroyed.
    ///
    /// `None`, with nothing read, when a stop is less than its start; when
    /// the array is shorter than the rows times the rounded width; when
    /// `temprp` is `rp`, was not made by `InitRastPort`, only reads, or has
    /// a bitmap that is too narrow, not planar or of another depth; and when
    /// `rp` has no bitmap, or has no layer and the rectangle is not wholly
    /// inside its bitmap.
    ///
    /// ```no_run
    /// let gfx = amiga_sys::Graphics::open(37)?;
    /// let bitmap = gfx.InitBitMap(2, 64, 16).ok_or("no chip memory")?;
    /// let rp = gfx.InitRastPort(&bitmap).ok_or("no memory")?;
    /// gfx.SetAPen(&rp, 3);
    /// gfx.WritePixel(&rp, 5, 2);
    /// let scratch = gfx.InitBitMap(2, 16, 1).ok_or("no chip memory")?;
    /// let temprp = gfx.InitRastPort(&scratch).ok_or("no memory")?;
    /// let mut pens = [0u8; 16 * 4];
    /// gfx.ReadPixelArray8(&rp, 0, 0, 9, 3, &mut pens, &temprp).ok_or("not read")?;
    /// assert_eq!(pens[2 * 16 + 5], 3);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn ReadPixelArray8(&self, rp: &RastPort<'_>, xstart: t::UWORD, ystart: t::UWORD, xstop: t::UWORD, ystop: t::UWORD, array: &mut [u8], temprp: &RastPort<'_>) -> Option<t::LONG> {
        if xstart > xstop || ystart > ystop || xstop > i16::MAX as u16 || ystop > i16::MAX as u16 || !self.inside(rp, xstart as i32, ystart as i32, xstop as i32, ystop as i32) {
            return None;
        }
        let (rounded, tall) = (((xstop - xstart) as usize + 16) & !15, (ystop - ystart) as usize + 1);
        // SAFETY: the guards keep both RastPorts and their bitmaps valid;
        // `inside` found a bitmap in `rp`, and one that is a standard bitmap
        // has fields that may be read.
        let scratch_fits = unsafe {
            let (source, scratch) = ((*rp.rp.as_ptr()).BitMap, (*temprp.rp.as_ptr()).BitMap);
            let depth = |bitmap: *const t::BitMap| if self.version() >= 39 { GetBitMapAttr(self.as_raw(), bitmap, t::BMA_DEPTH) } else { (*bitmap).Depth as t::ULONG };
            temprp.owned && !temprp.read_only && temprp.rp != rp.rp && !scratch.is_null() && scratch != source && self.blitter_takes(scratch) == Some(true) && self.extent(scratch).0 as usize >= rounded && depth(scratch) == depth(source)
        };
        if !scratch_fits || array.len() / rounded < tall {
            return None;
        }
        // SAFETY: the rectangle is ordered and clipped or inside the bitmap
        // of a valid RastPort; the array is writable for a rounded width for
        // each row; the scratch RastPort was set up by InitRastPort, has no
        // layer, and has a planar bitmap of its own that is wide and deep enough.
        Some(unsafe { ReadPixelArray8(self.as_raw(), rp.rp.as_ptr(), xstart, ystart, xstop, ystop, array.as_mut_ptr(), temprp.rp.as_ptr()) })
    }

    /// Sets the font `Text` uses and clears the soft styles (`SetFont`). The
    /// RastPort keeps a pointer to the font, so the font is borrowed for as
    /// long as the RastPort exists: open the font before making the RastPort.
    ///
    /// A window's RastPort from `intuition::Window::rport` has the font
    /// only until that guard is dropped: the window's own font is then set
    /// back, so set the font again in each guard, or give the window the
    /// font to keep with `intuition::Window::set_font`.
    ///
    /// False, with nothing done, for a RastPort borrowed with
    /// [`RastPort::from_raw`]: it outlives its guard, and would keep the
    /// pointer after the font is closed. Use the raw `SetFont` there and
    /// keep the font open for as long as that RastPort has it.
    pub fn SetFont<'a>(&self, rp: &RastPort<'a>, textFont: &'a TextFont<'_>) -> bool {
        let settable = rp.owned || !rp.restore.is_null();
        if settable {
            // SAFETY: the guard keeps the RastPort valid and the font stays open for the
            // guard's lifetime. The structure is this guard's own and is freed, or
            // given up to unsafe code, when the guard goes; or it is a window's, and
            // gets the window's font back when the guard goes.
            unsafe { SetFont(self.as_raw(), rp.rp.as_ptr(), textFont.font.as_ptr()) };
        }
        settable
    }

    /// The style bits `SetSoftStyle` can change for the RastPort's font
    /// (`AskSoftStyle`); zero when it has no font.
    pub fn AskSoftStyle(&self, rp: &RastPort<'_>) -> t::ULONG {
        // SAFETY: the guard keeps the RastPort and its font valid.
        unsafe { if (*rp.rp.as_ptr()).Font.is_null() { 0 } else { AskSoftStyle(self.as_raw(), rp.rp.as_ptr()) } }
    }

    /// Sets those algorithmic style bits (`FSF_BOLD`, `FSF_ITALIC`,
    /// `FSF_UNDERLINED`) of `style` that `enable` selects and returns the
    /// resulting style (`SetSoftStyle`); zero when the RastPort has no font.
    pub fn SetSoftStyle(&self, rp: &RastPort<'_>, style: t::ULONG, enable: t::ULONG) -> t::ULONG {
        // SAFETY: the guard keeps the RastPort and its font valid; bits the font does not allow are ignored.
        unsafe { if (*rp.rp.as_ptr()).Font.is_null() { 0 } else { SetSoftStyle(self.as_raw(), rp.rp.as_ptr(), style, enable) } }
    }

    /// Draws the outline of an ellipse with horizontal radius `a` and
    /// vertical radius `b` (`DrawEllipse`). False, with nothing drawn, when
    /// a radius is not positive, when the ellipse reaches beyond the 16-bit
    /// coordinates, when the RastPort has no layer and the ellipse is not
    /// wholly inside its bitmap, or when `a * a * b` or `a * b * b` is more
    /// than 134217728 (2 to the 27th: 512 for equal radii). The Autodoc
    /// gives no limit for the radii, but the error terms an ellipse is
    /// stepped with grow as those products, and a vector whose 32-bit
    /// arithmetic overflowed could plot outside a bitmap that has no layer;
    /// the limit leaves a factor of 16 below 2 to the 31st for the small
    /// multiples of the products such arithmetic holds.
    pub fn DrawEllipse(&self, rp: &RastPort<'_>, xCenter: t::WORD, yCenter: t::WORD, a: t::WORD, b: t::WORD) -> bool {
        let (left, top, right, bottom) = (xCenter as i32 - a as i32, yCenter as i32 - b as i32, xCenter as i32 + a as i32, yCenter as i32 + b as i32);
        let (wide, tall) = (a as i64, b as i64);
        let ok = a > 0 && b > 0 && wide * wide * tall <= 1 << 27 && wide * tall * tall <= 1 << 27 && left >= i16::MIN as i32 && top >= i16::MIN as i32 && right <= i16::MAX as i32 && bottom <= i16::MAX as i32 && self.draws(rp, left, top, right, bottom);
        if ok {
            // SAFETY: the guard keeps the RastPort valid; the radii are positive and small
            // enough for 32-bit error terms, and the ellipse is clipped or inside the bitmap.
            unsafe { DrawEllipse(self.as_raw(), rp.rp.as_ptr(), xCenter, yCenter, a, b) };
        }
        ok
    }

    /// Draws lines from the pen position through each (x, y) pair in turn
    /// (`PolyDraw`). False, with nothing drawn, for more than 32767 points,
    /// or when the RastPort has no layer and the pen position or a point is
    /// outside its bitmap.
    pub fn PolyDraw(&self, rp: &RastPort<'_>, polyTable: &[[t::WORD; 2]]) -> bool {
        if polyTable.is_empty() {
            return true;
        }
        let (x, y) = rp.position();
        let bounds = polyTable.iter().fold((x, y, x, y), |(left, top, right, bottom), point| (left.min(point[0]), top.min(point[1]), right.max(point[0]), bottom.max(point[1])));
        let ok = polyTable.len() <= i16::MAX as usize && self.draws(rp, bounds.0 as i32, bounds.1 as i32, bounds.2 as i32, bounds.3 as i32);
        if ok {
            // SAFETY: the guard keeps the RastPort valid, the table holds that many pairs
            // of words, and every line is clipped or inside the bitmap.
            unsafe { PolyDraw(self.as_raw(), rp.rp.as_ptr(), polyTable.len() as t::WORD, polyTable.as_ptr().cast()) };
        }
        ok
    }

    /// Moves the pixels of a rectangle by (`dx`, `dy`) towards the top left
    /// and fills what is vacated with the secondary pen (`ScrollRaster`).
    /// With a layer the rectangle is first cut down to the layer. False, with
    /// nothing done, when a maximum is less than its minimum, when the
    /// RastPort has no layer and the rectangle is not wholly inside its
    /// bitmap, or when a distance is not less than that side of the
    /// rectangle: the Autodoc does not say what the vector then does (use
    /// `RectFill` or `EraseRect` to empty a rectangle). On a simple-refresh window the scrolled-in damage arrives as
    /// a refresh event.
    pub fn ScrollRaster(&self, rp: &RastPort<'_>, dx: t::WORD, dy: t::WORD, xMin: t::WORD, yMin: t::WORD, xMax: t::WORD, yMax: t::WORD) -> bool {
        let Some([xMin, yMin, xMax, yMax]) = self.scroll(rp, dx, dy, xMin, yMin, xMax, yMax) else { return false };
        // SAFETY: the guard keeps the RastPort valid; the rectangle is ordered, and clipped or inside the bitmap.
        unsafe { ScrollRaster(self.as_raw(), rp.rp.as_ptr(), dx, dy, xMin, yMin, xMax, yMax) };
        true
    }

    /// Fills a rectangle with the layer's backfill hook, or clears it when
    /// the RastPort has no layer (`EraseRect`). False, with nothing done,
    /// when a maximum is less than its minimum, or the RastPort has no layer
    /// and the rectangle is not wholly inside its bitmap.
    pub fn EraseRect(&self, rp: &RastPort<'_>, xMin: t::WORD, yMin: t::WORD, xMax: t::WORD, yMax: t::WORD) -> bool {
        let ok = xMin <= xMax && yMin <= yMax && self.draws(rp, xMin as i32, yMin as i32, xMax as i32, yMax as i32);
        if ok {
            // SAFETY: the guard keeps the RastPort and its layer valid; the rectangle is ordered, and clipped or inside the bitmap.
            unsafe { EraseRect(self.as_raw(), rp.rp.as_ptr(), xMin, yMin, xMax, yMax) };
        }
        ok
    }

    /// Copies or combines a rectangle of a bitmap into a RastPort
    /// (`BltBitMapRastPort`); `minterm` 0xC0 copies. False, with nothing
    /// done, when the size is less than 1 or more than the blitter handles,
    /// when the source rectangle is not wholly inside the bitmap, or when
    /// the RastPort has no layer and the destination is not wholly inside
    /// its bitmap.
    pub fn BltBitMapRastPort(&self, srcBitMap: &BitMap<'_>, xSrc: t::WORD, ySrc: t::WORD, destRP: &RastPort<'_>, xDest: t::WORD, yDest: t::WORD, xSize: t::WORD, ySize: t::WORD, minterm: t::UBYTE) -> bool {
        let ok = self.inside_bitmap(srcBitMap, xSrc, ySrc, xSize, ySize) && self.blit_target_ok(destRP, xDest, yDest, xSize, ySize);
        if ok {
            // SAFETY: the guards keep both valid; the source lies inside its bitmap and the destination is clipped or inside its bitmap.
            unsafe { BltBitMapRastPort(self.as_raw(), srcBitMap.bitmap.as_ptr(), xSrc, ySrc, destRP.rp.as_ptr(), xDest, yDest, xSize, ySize, minterm) };
        }
        ok
    }

    /// Copies or combines a rectangle from one RastPort to another, or
    /// within one, through their layers (`ClipBlit`); `minterm` 0xC0 copies.
    /// False, with nothing done, when the size is less than 1 or more than
    /// the blitter handles, or when a RastPort has no layer and its
    /// rectangle is not wholly inside its bitmap.
    pub fn ClipBlit(&self, srcRP: &RastPort<'_>, xSrc: t::WORD, ySrc: t::WORD, destRP: &RastPort<'_>, xDest: t::WORD, yDest: t::WORD, xSize: t::WORD, ySize: t::WORD, minterm: t::UBYTE) -> bool {
        let ok = self.blit_source_ok(srcRP, xSrc, ySrc, xSize, ySize) && self.blit_target_ok(destRP, xDest, yDest, xSize, ySize);
        if ok {
            // SAFETY: the guards keep both RastPorts valid and each rectangle is clipped or inside its bitmap.
            unsafe { ClipBlit(self.as_raw(), srcRP.rp.as_ptr(), xSrc, ySrc, destRP.rp.as_ptr(), xDest, yDest, xSize, ySize, minterm) };
        }
        ok
    }

    /// Opens the font in memory that best matches a name such as
    /// `topaz.font`, a height, `FSF_` style bits and `FPF_` flags
    /// (`OpenFont`). `None` when no font of that name is in memory; fonts on
    /// disk are opened by diskfont.library. The `FSF_TAGGED` style bit is
    /// ignored: this method passes no tags.
    ///
    /// ```no_run
    /// let gfx = amiga_sys::Graphics::open(37)?;
    /// let topaz = gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz")?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn OpenFont(&self, name: &core::ffi::CStr, ySize: t::UWORD, style: t::UBYTE, flags: t::UBYTE) -> Option<TextFont<'_>> {
        let attr = t::TextAttr { ta_Name: name.as_ptr() as t::STRPTR, ta_YSize: ySize, ta_Style: style & !(t::FSF_TAGGED as t::UBYTE), ta_Flags: flags };
        // SAFETY: the structure and its NUL-terminated name are valid for the call, and it claims no tags.
        let font = NonNull::new(unsafe { OpenFont(self.as_raw(), &attr) })?;
        Some(TextFont { gfx: self, font })
    }

    /// Closes a font (`CloseFont`), as dropping it does.
    pub fn CloseFont(&self, textFont: TextFont<'_>) {
        drop(textFont);
    }

    /// The largest extent any character of the font has (`FontExtent`).
    pub fn FontExtent(&self, font: &TextFont<'_>) -> t::TextExtent {
        let mut extent = MaybeUninit::<t::TextExtent>::zeroed();
        // SAFETY: the font is open and the vector fills the structure, for which zero is valid.
        unsafe {
            FontExtent(self.as_raw(), font.font.as_ptr(), extent.as_mut_ptr());
            extent.assume_init()
        }
    }

    /// Makes an empty region (`NewRegion`). `None` when memory is short.
    ///
    /// ```no_run
    /// use amiga_sys::types::Rectangle;
    /// let gfx = amiga_sys::Graphics::open(37)?;
    /// let mut region = gfx.NewRegion().ok_or("no memory")?;
    /// if !gfx.OrRectRegion(&mut region, &Rectangle { MinX: 0, MinY: 0, MaxX: 99, MaxY: 49 }) {
    ///     return Err("no memory".into());
    /// }
    /// if !gfx.AndRectRegion(&mut region, &Rectangle { MinX: 50, MinY: 0, MaxX: 199, MaxY: 99 }) {
    ///     return Err("no memory, or graphics.library V40 or older".into());
    /// }
    /// assert_eq!(region.bounds().MinX, 50);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn NewRegion(&self) -> Option<Region<'_>> {
        // SAFETY: NewRegion takes no arguments.
        let region = NonNull::new(unsafe { NewRegion(self.as_raw()) })?;
        Some(Region { gfx: self, region, poisoned: false })
    }

    /// Frees a region (`DisposeRegion`), as dropping it does.
    pub fn DisposeRegion(&self, region: Region<'_>) {
        drop(region);
    }

    /// Empties a region (`ClearRegion`). False, with nothing done, for a
    /// poisoned region.
    pub fn ClearRegion(&self, region: &mut Region<'_>) -> bool {
        if !region.poisoned {
            // SAFETY: the guard owns a valid region whose list no failed operation has damaged.
            unsafe { ClearRegion(self.as_raw(), region.region.as_ptr()) };
        }
        !region.poisoned
    }

    /// Adds a rectangle to a region (`OrRectRegion`). A rectangle whose
    /// maximum is less than its minimum holds nothing and changes nothing.
    /// False when memory ran out, or for a poisoned region. The Autodoc:
    /// "The region is left unchanged in case of failure", but "V40 releases
    /// and before may have left the region in an inconsistent state in case
    /// of failure": there a failure poisons the region.
    pub fn OrRectRegion(&self, region: &mut Region<'_>, rectangle: &t::Rectangle) -> bool {
        // SAFETY: the guard owns a valid, undamaged region and the rectangle is read during the call.
        !region.poisoned && (!holds_pixels(rectangle) || region.settle(unsafe { OrRectRegion(self.as_raw(), region.region.as_ptr(), rectangle) } != 0))
    }

    /// Keeps only the part of a region inside a rectangle (`AndRectRegion`).
    /// A rectangle whose maximum is less than its minimum holds nothing, so
    /// the region becomes empty, in every version.
    ///
    /// False, with the region untouched, when memory ran out or the region
    /// is poisoned. The Autodoc: "Releases up to V40 did not return a
    /// success indicator, but may have failed in out-of-memory situation
    /// nevertheless. V40 releases and before may have left the region in an
    /// inconsistent state in case of failure." A failure there cannot be
    /// seen, so in graphics.library V40 and older this method returns false
    /// without calling the vector for a rectangle that holds pixels; the
    /// raw `AndRectRegion` remains.
    pub fn AndRectRegion(&self, region: &mut Region<'_>, rectangle: &t::Rectangle) -> bool {
        if !holds_pixels(rectangle) {
            return self.ClearRegion(region);
        }
        if region.poisoned || self.version() <= 40 {
            return false;
        }
        // SAFETY: the guard owns a valid, undamaged region and the rectangle is read
        // during the call. From V41 the vector returns the BOOL the Autodoc describes.
        unsafe { AndRectRegion(self.as_raw(), region.region.as_ptr(), rectangle) != 0 }
    }

    /// Adds the parts of a rectangle outside a region and removes those
    /// inside it (`XorRectRegion`). A rectangle whose maximum is less than
    /// its minimum holds nothing and changes nothing.
    /// False when memory ran out, or for a poisoned region. The Autodoc:
    /// "The region is left unchanged in case of failure", but "V40 releases
    /// and before may have left the region in an inconsistent state in case
    /// of failure": there a failure poisons the region.
    pub fn XorRectRegion(&self, region: &mut Region<'_>, rectangle: &t::Rectangle) -> bool {
        // SAFETY: the guard owns a valid, undamaged region and the rectangle is read during the call.
        !region.poisoned && (!holds_pixels(rectangle) || region.settle(unsafe { XorRectRegion(self.as_raw(), region.region.as_ptr(), rectangle) } != 0))
    }

    /// Removes a rectangle from a region (`ClearRectRegion`). A rectangle
    /// whose maximum is less than its minimum holds nothing and changes
    /// nothing.
    /// False when memory ran out, or for a poisoned region. The Autodoc:
    /// "The region is left unchanged in case of failure", but "V40 releases
    /// and before may have left the region in an inconsistent state in case
    /// of failure": there a failure poisons the region.
    pub fn ClearRectRegion(&self, region: &mut Region<'_>, rectangle: &t::Rectangle) -> bool {
        // SAFETY: the guard owns a valid, undamaged region and the rectangle is read during the call.
        !region.poisoned && (!holds_pixels(rectangle) || region.settle(unsafe { ClearRectRegion(self.as_raw(), region.region.as_ptr(), rectangle) } != 0))
    }

    /// Adds `srcRegion` to `destRegion` (`OrRegionRegion`). False when
    /// memory ran out, and `destRegion` may then hold part of the result
    /// ("the target region may be partially updated"); false with nothing
    /// done when either region is poisoned.
    pub fn OrRegionRegion(&self, srcRegion: &Region<'_>, destRegion: &mut Region<'_>) -> bool {
        // SAFETY: the guards own two valid, undamaged regions, which the borrows prove distinct.
        !srcRegion.poisoned && !destRegion.poisoned && unsafe { OrRegionRegion(self.as_raw(), srcRegion.region.as_ptr(), destRegion.region.as_ptr()) } != 0
    }

    /// Leaves in `destRegion` what is in exactly one of the two regions
    /// (`XorRegionRegion`). False when memory ran out, and `destRegion` may
    /// then hold part of the result ("the target region may be partially
    /// updated"); false with nothing done when either region is poisoned.
    pub fn XorRegionRegion(&self, srcRegion: &Region<'_>, destRegion: &mut Region<'_>) -> bool {
        // SAFETY: the guards own two valid, undamaged regions, which the borrows prove distinct.
        !srcRegion.poisoned && !destRegion.poisoned && unsafe { XorRegionRegion(self.as_raw(), srcRegion.region.as_ptr(), destRegion.region.as_ptr()) } != 0
    }

    /// Leaves in `destRegion` what is in both regions (`AndRegionRegion`).
    /// False when memory ran out, and `destRegion` may then hold part of the
    /// result ("the target region may be partially updated"); false with
    /// nothing done when either region is poisoned.
    pub fn AndRegionRegion(&self, srcRegion: &Region<'_>, destRegion: &mut Region<'_>) -> bool {
        // SAFETY: the guards own two valid, undamaged regions, which the borrows prove distinct.
        !srcRegion.poisoned && !destRegion.poisoned && unsafe { AndRegionRegion(self.as_raw(), srcRegion.region.as_ptr(), destRegion.region.as_ptr()) } != 0
    }

    /// Allocates one bitplane of chip memory, `width` by `height` pixels
    /// (`AllocRaster`). `None` when memory is short or a side is zero.
    pub fn AllocRaster(&self, width: t::UWORD, height: t::UWORD) -> Option<Raster<'_>> {
        if width == 0 || height == 0 {
            return None;
        }
        // SAFETY: the size is not zero.
        let plane = NonNull::new(unsafe { AllocRaster(self.as_raw(), width, height) })?;
        Some(Raster { gfx: self, plane, width, height })
    }

    /// Frees a bitplane (`FreeRaster`), as dropping it does.
    pub fn FreeRaster(&self, raster: Raster<'_>) {
        drop(raster);
    }

    /// Allocates and initialises a colour map of 1 to 256 `entries`
    /// (`GetColorMap`); the Autodoc does not say which colours it starts
    /// with. `None` when memory is short or the number is out of that range.
    pub fn GetColorMap(&self, entries: t::LONG) -> Option<ColorMap<'_>> {
        if !(1..=256).contains(&entries) {
            return None;
        }
        // SAFETY: the number of entries is in range.
        let cm = NonNull::new(unsafe { GetColorMap(self.as_raw(), entries) })?;
        Some(ColorMap { gfx: self, cm, owned: true })
    }

    /// Frees a colour map (`FreeColorMap`), as dropping it does. One that is
    /// only borrowed is left alone.
    pub fn FreeColorMap(&self, colorMap: ColorMap<'_>) {
        drop(colorMap);
    }

    /// One colour of a colour map as 0x0RGB, four bits a component
    /// (`GetRGB4`). `None` when the map has no such entry.
    pub fn GetRGB4(&self, colorMap: &ColorMap<'_>, entry: t::LONG) -> Option<t::UWORD> {
        if entry < 0 || entry as usize >= colorMap.len() {
            return None;
        }
        // SAFETY: the guard keeps the colour map valid and the entry exists.
        let colour = unsafe { GetRGB4(self.as_raw(), colorMap.cm.as_ptr(), entry) };
        (colour != u32::MAX).then_some(colour as t::UWORD)
    }

    /// Sets one colour of a colour map from components of 0 to 15
    /// (`SetRGB4CM`). The display changes when the ViewPort using the map is
    /// next remade. False, with nothing changed, when the map has no such
    /// entry or a component is more than 15.
    pub fn SetRGB4CM(&self, colorMap: &ColorMap<'_>, index: t::WORD, red: t::UBYTE, green: t::UBYTE, blue: t::UBYTE) -> bool {
        let ok = index >= 0 && (index as usize) < colorMap.len() && red <= 15 && green <= 15 && blue <= 15;
        if ok {
            // SAFETY: the guard keeps the colour map valid and the entry exists.
            unsafe { SetRGB4CM(self.as_raw(), colorMap.cm.as_ptr(), index, red, green, blue) };
        }
        ok
    }

    /// Sets the first colours of a screen's ViewPort, one 0x0RGB word each
    /// with four bits a component, from colour 0 on, and shows them at once
    /// (`LoadRGB4`). On a public screen that changes the colours of every
    /// program on it. False, with nothing changed, when the screen's colour
    /// map has fewer entries than `colors` or the screen has none. No colours
    /// call nothing: Kickstart 3.0's `LoadRGB4` damages the colours given a
    /// count of 0.
    ///
    /// ```no_run
    /// use amiga_sys::intuition::ScreenTag;
    /// let gfx = amiga_sys::Graphics::open(37)?;
    /// let intuition = amiga_sys::Intuition::open(37)?;
    /// let screen = intuition.OpenScreenTagList(&[ScreenTag::Depth(2), ScreenTag::Quiet(true)]).map_err(|_| "no screen")?;
    /// // Black, white, red and blue.
    /// assert!(gfx.LoadRGB4(&screen, &[0x000, 0xFFF, 0xF00, 0x00F]));
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn LoadRGB4(&self, screen: &crate::intuition::Screen<'_>, colors: &[t::UWORD]) -> bool {
        let fits = colors.len() <= i16::MAX as usize && screen.color_map(self).is_some_and(|map| colors.len() <= map.len());
        if fits && !colors.is_empty() {
            // SAFETY: the screen is open while its guard is borrowed, so its
            // ViewPort is valid; its colour map has an entry for each word,
            // and the words are readable for their count, which fits a WORD.
            unsafe { LoadRGB4(self.as_raw(), screen.view_port().as_ptr(), colors.as_ptr().cast_mut(), colors.len() as t::WORD) };
        }
        fits
    }

    /// What the display database holds about a display mode
    /// (`GetDisplayInfoData`): `T` is `DisplayInfo`, `DimensionInfo`,
    /// `MonitorInfo` or `NameInfo` from [`crate::types`]. `None` when the
    /// database has nothing of that kind for the mode. A structure the
    /// system filled only in part is zero in the rest; its `Header.Length`
    /// says how much is valid.
    ///
    /// ```no_run
    /// use amiga_sys::types::{DimensionInfo, INVALID_ID};
    /// let gfx = amiga_sys::Graphics::open(37)?;
    /// let mut mode = gfx.NextDisplayInfo(INVALID_ID as u32);
    /// while mode != INVALID_ID as u32 {
    ///     if let Some(size) = gfx.GetDisplayInfoData::<DimensionInfo>(mode) {
    ///         let _width = size.Nominal.MaxX - size.Nominal.MinX + 1;
    ///     }
    ///     mode = gfx.NextDisplayInfo(mode);
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn GetDisplayInfoData<T: DisplayData>(&self, displayID: t::ULONG) -> Option<T> {
        let mut data = MaybeUninit::<T>::zeroed();
        // SAFETY: the buffer is writable for the size given; with a NULL handle the vector looks the mode up itself.
        let copied = unsafe { GetDisplayInfoData(self.as_raw(), core::ptr::null_mut(), data.as_mut_ptr().cast(), core::mem::size_of::<T>() as t::ULONG, T::TAG, displayID) };
        // SAFETY: T is one of four NDK structures of numbers and pointers, for which zero is valid.
        (copied != 0).then(|| unsafe { data.assume_init() })
    }
}

/// A level handle of this library ([`V39`], [`V40`]): it names the borrow
/// of the [`Library`] it was made from, so that a guard a level's method
/// returns borrows the library and not the short-lived handle, and
/// `gfx.v39()?.AllocBitMap(..)` can be returned from a function.
pub trait Level<'a>: sealed::Sealed {
    /// The library the handle was made from.
    fn library(&self) -> &'a Library;
}

impl sealed::Sealed for V39<'_> {}
impl<'a> Level<'a> for V39<'a> {
    fn library(&self) -> &'a Library { self.0 }
}
impl sealed::Sealed for V40<'_> {}
impl<'a> Level<'a> for V40<'a> {
    fn library(&self) -> &'a Library { self.0.0 }
}

impl V39<'_> {
    /// Allocates a bitmap and its planes (`AllocBitMap`), freed when the
    /// result is dropped. `flags` may hold `BMF_CLEAR`, `BMF_DISPLAYABLE` and
    /// `BMF_INTERLEAVED`. The size `GetBitMapAttr` reports may be larger
    /// than asked for.
    ///
    /// `None` when memory is short; when another flag is set; when `depth`
    /// is not 1 to 8; when the size is zero or more than the blitter
    /// handles (992 by 1024 pixels on the original chip set, 32752 by 32767
    /// with ECS or AGA, and for an interleaved bitmap 4095 bytes a row of
    /// all planes and 32768 rows of all planes); or when the system made a
    /// bitmap that is not a standard planar one, as a graphics card's
    /// software may: allocate that with the raw vector. The result borrows
    /// the library, not this level handle.
    ///
    /// ```no_run
    /// use amiga_sys::types::BMF_CLEAR;
    /// let gfx = amiga_sys::Graphics::open(39)?;
    /// let bitmap = gfx.v39().ok_or("needs Kickstart 3.0")?.AllocBitMap(320, 200, 4, BMF_CLEAR, None).ok_or("no chip memory")?;
    /// let rp = gfx.InitRastPort(&bitmap).ok_or("no memory")?;
    /// gfx.SetAPen(&rp, 5);
    /// gfx.WritePixel(&rp, 10, 10);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AllocBitMap<'a>(&self, sizex: t::ULONG, sizey: t::ULONG, depth: t::ULONG, flags: t::ULONG, friend_bitmap: Option<&BitMap<'_>>) -> Option<BitMap<'a>>
    where
        Self: Level<'a>,
    {
        if flags & !(t::BMF_CLEAR | t::BMF_DISPLAYABLE | t::BMF_INTERLEAVED) != 0 || !self.bitmap_size_ok(sizex, sizey, depth) {
            return None;
        }
        let friend = friend_bitmap.map_or(core::ptr::null(), |friend| friend.bitmap.as_ptr().cast_const());
        // SAFETY: the size, depth and flags are in range and the friend is a valid bitmap or NULL.
        let bitmap = NonNull::new(unsafe { AllocBitMap(self.as_raw(), sizex, sizey, depth, flags, friend) })?;
        // From here the guard frees the bitmap if it cannot be used.
        let guard = BitMap { gfx: self.library(), bitmap, owner: Owner::AllocBitMap, read_only: false };
        // SAFETY: the bitmap was just allocated and is valid.
        if unsafe { self.blitter_takes(bitmap.as_ptr()) } != Some(true) {
            return None;
        }
        Some(guard)
    }

    /// Frees a bitmap (`FreeBitMap`) once the blitter has finished, as
    /// dropping it does. One that is only borrowed is left alone.
    pub fn FreeBitMap(&self, bm: BitMap<'_>) {
        drop(bm);
    }

    /// One attribute of a bitmap (`GetBitMapAttr`): `BMA_WIDTH`,
    /// `BMA_HEIGHT`, `BMA_DEPTH` or `BMA_FLAGS`. Zero for any other number.
    pub fn GetBitMapAttr(&self, bm: &BitMap<'_>, attrnum: t::ULONG) -> t::ULONG {
        // SAFETY: the guard keeps the bitmap valid; unknown attributes return zero.
        unsafe { GetBitMapAttr(self.as_raw(), bm.bitmap.as_ptr(), attrnum) }
    }

    /// The primary pen (`GetAPen`).
    pub fn GetAPen(&self, rp: &RastPort<'_>) -> t::ULONG {
        // SAFETY: the guard keeps the RastPort valid.
        unsafe { GetAPen(self.as_raw(), rp.rp.as_ptr()) }
    }

    /// The secondary pen (`GetBPen`).
    pub fn GetBPen(&self, rp: &RastPort<'_>) -> t::ULONG {
        // SAFETY: the guard keeps the RastPort valid.
        unsafe { GetBPen(self.as_raw(), rp.rp.as_ptr()) }
    }

    /// The drawing mode (`GetDrMd`).
    pub fn GetDrMd(&self, rp: &RastPort<'_>) -> t::ULONG {
        // SAFETY: the guard keeps the RastPort valid.
        unsafe { GetDrMd(self.as_raw(), rp.rp.as_ptr()) }
    }

    /// The area outline pen (`GetOutlinePen`).
    pub fn GetOutlinePen(&self, rp: &RastPort<'_>) -> t::ULONG {
        // SAFETY: the guard keeps the RastPort valid.
        unsafe { GetOutlinePen(self.as_raw(), rp.rp.as_ptr()) }
    }

    /// Sets the area outline pen, turns outlining on and returns the
    /// previous pen (`SetOutlinePen`).
    pub fn SetOutlinePen(&self, rp: &RastPort<'_>, pen: t::ULONG) -> t::ULONG {
        // SAFETY: the guard keeps the RastPort valid; any pen number is accepted.
        unsafe { SetOutlinePen(self.as_raw(), rp.rp.as_ptr(), pen) }
    }

    /// Sets which bits of a pixel drawing may change (`SetWriteMask`).
    /// False when the display device cannot mask bits, and for a RastPort without a bitmap.
    pub fn SetWriteMask(&self, rp: &RastPort<'_>, msk: t::ULONG) -> bool {
        // SAFETY: the guard keeps the RastPort valid and it has a bitmap for the vector to ask about; any mask is accepted.
        unsafe { !(*rp.rp.as_ptr()).BitMap.is_null() && SetWriteMask(self.as_raw(), rp.rp.as_ptr(), msk) != 0 }
    }

    /// Promises that no pen above `maxpen` will be drawn with or over, so
    /// drawing may skip the planes above it (`SetMaxPen`). Nothing is done
    /// for a RastPort without a bitmap.
    pub fn SetMaxPen(&self, rp: &RastPort<'_>, maxpen: t::ULONG) {
        // SAFETY: the guard keeps the RastPort valid and it has a bitmap for the vector to ask about; the pen only sets its write mask.
        unsafe {
            if !(*rp.rp.as_ptr()).BitMap.is_null() {
                SetMaxPen(self.as_raw(), rp.rp.as_ptr(), maxpen);
            }
        }
    }

    /// Sets both pens and the drawing mode at once (`SetABPenDrMd`).
    pub fn SetABPenDrMd(&self, rp: &RastPort<'_>, apen: t::ULONG, bpen: t::ULONG, drawmode: t::ULONG) {
        // SAFETY: the guard keeps the RastPort valid; any pens and mode are accepted.
        unsafe { SetABPenDrMd(self.as_raw(), rp.rp.as_ptr(), apen, bpen, drawmode) };
    }

    /// Sets one colour of a colour map from 32-bit left-justified
    /// components (`SetRGB32CM`). False, with nothing changed, when the map
    /// has no entry `n`.
    pub fn SetRGB32CM(&self, cm: &ColorMap<'_>, n: t::ULONG, r: t::ULONG, g: t::ULONG, b: t::ULONG) -> bool {
        let ok = (n as usize) < cm.len();
        if ok {
            // SAFETY: the guard keeps the colour map valid and the entry exists.
            unsafe { SetRGB32CM(self.as_raw(), cm.cm.as_ptr(), n, r, g, b) };
        }
        ok
    }

    /// Reads `table.len()` colours starting at `firstcolor` as red, green
    /// and blue 32-bit left-justified fractions (`GetRGB32`). False, with
    /// nothing read, when the map does not hold all of them.
    pub fn GetRGB32(&self, cm: &ColorMap<'_>, firstcolor: t::ULONG, table: &mut [[t::ULONG; 3]]) -> bool {
        let ok = firstcolor as usize <= cm.len() && table.len() <= cm.len() - firstcolor as usize;
        if ok && !table.is_empty() {
            // SAFETY: the guard keeps the colour map valid, the entries exist and the table holds three longwords for each.
            unsafe { GetRGB32(self.as_raw(), cm.cm.as_ptr(), firstcolor, table.len() as t::ULONG, table.as_mut_ptr().cast()) };
        }
        ok
    }

    /// The pen whose colour is closest to the one given (`FindColor`),
    /// looking at pens 0 to `maxcolor`, or with -1 at those a drawing could
    /// use. Nothing is allocated: the pen may change colour at any time
    /// unless the caller owns it. A `maxcolor` beyond the map means its last
    /// entry. Without palette sharing, -1 means every entry: graphics.library
    /// 47 then reads one entry past the map and can answer with it, so the
    /// last entry is passed instead.
    pub fn FindColor(&self, cm: &ColorMap<'_>, r: t::ULONG, g: t::ULONG, b: t::ULONG, maxcolor: t::LONG) -> t::LONG {
        if cm.is_empty() {
            return -1;
        }
        let last = cm.len() as t::LONG - 1;
        // SAFETY: the guard keeps the colour map valid; the field is read.
        let shared = !unsafe { (*cm.cm.as_ptr()).PalExtra }.is_null();
        let maxcolor = if maxcolor < 0 { if shared { -1 } else { last } } else { maxcolor.min(last) };
        // SAFETY: the guard keeps the colour map valid and the search stays inside it.
        unsafe { FindColor(self.as_raw(), cm.cm.as_ptr(), r, g, b, maxcolor) }
    }

    /// The colour map's sharing structure, without which pens cannot be obtained.
    fn shares(cm: &ColorMap<'_>) -> bool {
        // SAFETY: the guard keeps a colour map that a V39 GetColorMap allocated.
        unsafe { !(*cm.cm.as_ptr()).PalExtra.is_null() }
    }

    /// Obtains palette entry `n`, or any free one for `None`, and sets it to
    /// the colour given as 32-bit left-justified fractions (`ObtainPen`).
    /// `flags` may hold `PEN_EXCLUSIVE` and `PEN_NO_SETCOLOR`. The entry is
    /// released when the result is dropped.
    ///
    /// `None` when no such entry is free, when another flag is set, or when
    /// the colour map has no palette sharing: every Intuition screen's has,
    /// one from `GetColorMap` has not until `AttachPalExtra`.
    pub fn ObtainPen<'c>(&self, cm: &'c ColorMap<'_>, n: Option<t::ULONG>, r: t::ULONG, g: t::ULONG, b: t::ULONG, f: t::ULONG) -> Option<Pen<'c>> {
        if f & !(t::PEN_EXCLUSIVE | t::PEN_NO_SETCOLOR) != 0 || !Self::shares(cm) || n.is_some_and(|n| n as usize >= cm.len()) {
            return None;
        }
        // SAFETY: the guard keeps the colour map valid, it shares its palette, and the entry asked for exists.
        let pen = unsafe { ObtainPen(self.as_raw(), cm.cm.as_ptr(), n.unwrap_or(u32::MAX), r, g, b, f as t::LONG) };
        (pen != u32::MAX).then_some(Pen { gfx: cm.gfx, cm: cm.cm, pen })
    }

    /// Releases a palette entry (`ReleasePen`), as dropping it does.
    pub fn ReleasePen(&self, pen: Pen<'_>) {
        drop(pen);
    }

    /// Finds a shared palette entry close to the colour given as 32-bit
    /// left-justified fractions, or allocates one (`ObtainBestPenA` with
    /// `OBP_Precision` and `OBP_FailIfBad`). The entry is released when the
    /// result is dropped.
    ///
    /// `None` when the map has no sharable entry, when `fail_if_bad` is set
    /// and none is close enough, or when the colour map has no palette
    /// sharing (see [`V39::ObtainPen`]).
    pub fn ObtainBestPenA<'c>(&self, cm: &'c ColorMap<'_>, r: t::ULONG, g: t::ULONG, b: t::ULONG, precision: Precision, fail_if_bad: bool) -> Option<Pen<'c>> {
        if !Self::shares(cm) {
            return None;
        }
        let tags = crate::Tags::new().tag(t::OBP_Precision, precision as i32).tag(t::OBP_FailIfBad, fail_if_bad);
        // SAFETY: the guard keeps the colour map valid, it shares its palette, and the tag list is built here.
        let pen = unsafe { ObtainBestPenA(self.as_raw(), cm.cm.as_ptr(), r, g, b, tags.as_ptr()) };
        (pen >= 0).then_some(Pen { gfx: cm.gfx, cm: cm.cm, pen: pen as t::ULONG })
    }

    /// The display mode that best fits what the tags ask for
    /// (`BestModeIDA`), or `INVALID_ID`.
    ///
    /// The list may hold the `BIDTAG_` tags that carry numbers and
    /// `TAG_IGNORE`. `INVALID_ID` is returned without a call for a list with
    /// any other tag, `BIDTAG_ViewPort` included (use the raw vector for
    /// it); for a width or height tag of zero or more than 65535; for a
    /// depth or bits-per-gun tag of more than 255; and for a
    /// `BIDTAG_SourceID` that `FindDisplayInfo` does not know, since the
    /// vector reads that mode's database entry.
    ///
    /// ```no_run
    /// use amiga_sys::Tags;
    /// use amiga_sys::types::{BIDTAG_Depth, BIDTAG_NominalHeight, BIDTAG_NominalWidth, INVALID_ID};
    /// let gfx = amiga_sys::Graphics::open(39)?;
    /// let v39 = gfx.v39().ok_or("needs Kickstart 3.0")?;
    /// let tags = Tags::new().tag(BIDTAG_NominalWidth, 640u32).tag(BIDTAG_NominalHeight, 400u32).tag(BIDTAG_Depth, 4u32);
    /// let mode = v39.BestModeIDA(&tags);
    /// if mode == INVALID_ID as u32 { return Err("no such mode".into()); }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn BestModeIDA(&self, tags: &crate::Tags<'_>) -> t::ULONG {
        for item in tags.as_slice() {
            let ok = match item.ti_Tag {
                t::TAG_DONE | t::TAG_IGNORE | t::BIDTAG_DIPFMustHave | t::BIDTAG_DIPFMustNotHave | t::BIDTAG_MonitorID => true,
                // SAFETY: FindDisplayInfo accepts any number.
                t::BIDTAG_SourceID => !unsafe { FindDisplayInfo(self.as_raw(), item.ti_Data) }.is_null(),
                t::BIDTAG_NominalWidth | t::BIDTAG_NominalHeight | t::BIDTAG_DesiredWidth | t::BIDTAG_DesiredHeight => (1..=0xFFFF).contains(&item.ti_Data),
                t::BIDTAG_Depth | t::BIDTAG_RedBits | t::BIDTAG_GreenBits | t::BIDTAG_BlueBits => item.ti_Data <= 0xFF,
                _ => false,
            };
            if !ok {
                return t::INVALID_ID as t::ULONG;
            }
        }
        // SAFETY: the list ends with TAG_DONE and holds only tags whose data are numbers
        // in range, a source mode among them only if the database has it.
        unsafe { BestModeIDA(self.as_raw(), tags.as_ptr()) }
    }

    /// As [`Library::ScrollRaster`], but what is vacated is filled as
    /// `EraseRect` fills: with the layer's backfill hook (`ScrollRasterBF`).
    pub fn ScrollRasterBF(&self, rp: &RastPort<'_>, dx: t::WORD, dy: t::WORD, xMin: t::WORD, yMin: t::WORD, xMax: t::WORD, yMax: t::WORD) -> bool {
        let Some([xMin, yMin, xMax, yMax]) = self.scroll(rp, dx, dy, xMin, yMin, xMax, yMax) else { return false };
        // SAFETY: the guard keeps the RastPort and its layer valid; the rectangle is ordered, and clipped or inside the bitmap.
        unsafe { ScrollRasterBF(self.as_raw(), rp.rp.as_ptr(), dx, dy, xMin, yMin, xMax, yMax) };
        true
    }
}

impl V40<'_> {
    /// Writes a rectangle of pixels from an array of pen numbers, one byte
    /// a pixel, rows `bytesperrow` apart (`WriteChunkyPixels`). Before V45
    /// this is slow outside the CD32 and silently writes nothing when
    /// memory is short.
    ///
    /// False, with nothing written, when a stop is less than its start,
    /// when `bytesperrow` is less than the width, when the array is too
    /// short for the last pixel, or when the RastPort has no layer and the
    /// rectangle is not wholly inside its bitmap.
    pub fn WriteChunkyPixels(&self, rp: &RastPort<'_>, xstart: t::UWORD, ystart: t::UWORD, xstop: t::UWORD, ystop: t::UWORD, array: &[u8], bytesperrow: usize) -> bool {
        if xstart > xstop || ystart > ystop || xstop > i16::MAX as u16 || ystop > i16::MAX as u16 {
            return false;
        }
        let (wide, tall) = ((xstop - xstart) as usize + 1, (ystop - ystart) as usize + 1);
        let ok = bytesperrow >= wide && bytesperrow <= i32::MAX as usize / tall && array.len() >= (tall - 1) * bytesperrow + wide && self.draws(rp, xstart as i32, ystart as i32, xstop as i32, ystop as i32);
        if ok {
            // SAFETY: the guard keeps the RastPort valid, the rectangle is ordered and clipped
            // or inside the bitmap, and the array, which is only read, holds every pixel.
            unsafe { WriteChunkyPixels(self.as_raw(), rp.rp.as_ptr(), xstart, ystart, xstop, ystop, array.as_ptr().cast_mut(), bytesperrow as t::LONG) };
        }
        ok
    }
}
