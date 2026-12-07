//! Bitplanes, colour registers and the display's own structures: the places
//! where graphics.library hands out memory and pointers instead of values.
//! One of the two modules of this program with `unsafe` code; what it offers
//! the rest is safe.

use crate::ilbm::{Rgb, row_bytes};
use amiga_sys::{Graphics, Intuition};
use amiga_sys::gadtools::{MenuItem, Menus};
use amiga_sys::graphics::{self, BitMap, ColorMap, RastPort, V39};
use amiga_sys::intuition::{Screen, Window};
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

/// The bitmap a screen displays, borrowed for as long as the screen's guard
/// is. `None` when it is not a planar one (a graphics card's).
pub fn screen_bitmap<'s>(gfx: &'s Graphics, screen: &'s Screen<'_>) -> Option<BitMap<'s>> {
    // SAFETY: the screen is open while its guard is borrowed, and its
    // RastPort names the bitmap it displays, which lives as long as it does.
    unsafe { standard(gfx, NonNull::new((*screen.rast_port().as_ptr()).BitMap)?) }
}

/// A window together with the one RastPort guard that draws into it.
pub struct Canvas<'a> {
    // Dropped first: the guard must not outlive the window.
    port: RastPort<'a>,
    window: Window<'a>,
}

impl<'a> Canvas<'a> {
    pub fn new(gfx: &'a Graphics, window: Window<'a>) -> Canvas<'a> {
        // SAFETY: the RastPort of an open window, which this value keeps open
        // for as long as the guard lives. It has the window's live layer and
        // the screen's bitmap, the font Intuition opened for the window, and
        // no area pattern, TmpRas, AreaInfo or GelsInfo, since nothing has set
        // any. This is the only guard for it: the window is owned here.
        let port = unsafe { RastPort::from_raw(gfx, window.rast_port()) };
        Canvas { port, window }
    }

    pub fn port(&self) -> &RastPort<'a> {
        &self.port
    }

    pub fn window(&self) -> &Window<'a> {
        &self.window
    }
}

/// How many colour registers a screen has.
fn registers(screen: &Screen<'_>) -> Option<(NonNull<t::ColorMap>, usize)> {
    // SAFETY: the screen is open, so its ViewPort and the colour map
    // Intuition gave it are valid; two fields are read.
    unsafe {
        let map = NonNull::new((*screen.view_port().as_ptr()).ColorMap)?;
        Some((map, (*map.as_ptr()).Count as usize))
    }
}

/// Sets a screen's colours from the first of `colours`: all 24 bits with
/// `LoadRGB32` from graphics.library 39, four bits a component with
/// `LoadRGB4` before. Returns how many registers were set.
pub fn load_palette(gfx: &Graphics, gfx39: Option<&V39<'_>>, screen: &Screen<'_>, colours: &[Rgb]) -> usize {
    let Some((_, entries)) = registers(screen) else { return 0 };
    let colours = &colours[..colours.len().min(entries).min(256)];
    if colours.is_empty() {
        return 0;
    }
    match gfx39 {
        Some(v39) => {
            // One record: a count and first register, three longwords a colour, and a zero count to end.
            let mut table = vec![(colours.len() as u32) << 16];
            table.extend(colours.iter().flatten().map(|part| u32::from_be_bytes([*part; 4])));
            table.push(0);
            // SAFETY: the ViewPort of an open screen; the table is one
            // complete record and a terminator, and names only registers the
            // screen's colour map has.
            unsafe { v39.LoadRGB32(screen.view_port(), table.as_ptr()) };
        }
        None => {
            let table: Vec<u16> = colours.iter().map(|[red, green, blue]| (*red as u16 >> 4) << 8 | (*green as u16 >> 4) << 4 | *blue as u16 >> 4).collect();
            // SAFETY: the ViewPort of an open screen, whose colour map has at
            // least this many entries; the table holds a word for each.
            unsafe { gfx.LoadRGB4(screen.view_port(), table.as_ptr(), table.len() as i16) };
        }
    }
    colours.len()
}

/// The first `count` colours a screen shows, as its colour map has them.
pub fn screen_palette(gfx: &Graphics, gfx39: Option<&V39<'_>>, screen: &Screen<'_>, count: usize) -> Vec<Rgb> {
    let Some((map, entries)) = registers(screen) else { return Vec::new() };
    // SAFETY: Intuition allocated the screen's colour map with `GetColorMap`
    // and keeps it while the screen is open, which the borrow of the guard
    // ensures until this function returns. It is not owned.
    let map = unsafe { ColorMap::from_raw(gfx, map, false) };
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

/// The pen a menu item's text is written in; `None` for an item that is
/// not a text. The self test uses it to see which pen GadTools took.
pub fn item_text_pen(item: &MenuItem<'_>) -> Option<u8> {
    // L1 gap: `MenuItem` has no accessor for its `ItemFill`.
    // SAFETY: the item belongs to menus that are borrowed, so it and what
    // it points to are allocated; with `ITEMTEXT` its `ItemFill` is NULL or
    // an `IntuiText`, which GadTools made and nothing writes.
    unsafe {
        let item = item.as_raw().as_ref();
        (item.Flags as u32 & t::ITEMTEXT != 0).then(|| item.ItemFill.cast::<t::IntuiText>().as_ref()).flatten().map(|text| text.FrontPen)
    }
}

/// Makes one menu item name another as the next of a multiple selection
/// (`NextSelect`), which otherwise only a user does by picking several
/// items in one go; `MENUNULL` ends the chain. For the self test. False if
/// the menus are attached or have no such item.
pub fn chain_items(intuition: &Intuition, menus: &mut Menus<'_>, item: u16, next: u16) -> bool {
    // Only detached menus hand out an item to change.
    if menus.item_mut(item).is_none() {
        return false;
    }
    let Some(item) = intuition.ItemAddress(menus, item) else { return false };
    // L1 gap: nothing writes `NextSelect`; `MenuItemMut` has no setter for it.
    // SAFETY: the menus are borrowed exclusively and are no window's strip,
    // as the check above saw, so Intuition neither reads nor writes them;
    // the item is one of theirs, and one word of it is written.
    unsafe { (*item.as_raw().as_ptr()).NextSelect = next };
    true
}

/// Makes a window the active one again (`ActivateWindow`), after a
/// requester elsewhere took the user's input: menus belong to the active
/// window. Intuition does it a moment later.
pub fn activate(intuition: &Intuition, window: &Window<'_>) {
    // L1 gap: no safe `ActivateWindow`, though a window guard is all it needs.
    // SAFETY: the window is open, which its guard says; this is called once
    // for each requester the user has answered, not in a loop.
    unsafe { intuition.ActivateWindow(window.as_raw().as_ptr()) };
}
