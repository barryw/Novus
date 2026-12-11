//! graphics.library: off-screen bitmaps and RastPorts, a layered RastPort
//! borrowed from layers.library, regions, fonts, rasters, colour maps and
//! the display database. Nothing is displayed.

use crate::Check;
use amiga_sys::graphics::{BitMap, Precision, RastPort};
use amiga_sys::types as t;
use amiga_sys::{Graphics, Tags};
use std::ptr::NonNull;

const WIDE: i16 = 64;
const TALL: i16 = 32;
const INVALID: u32 = t::INVALID_ID as u32;

/// Runs `body` with task switching off and checks that it gives back all
/// the memory it took. The body must not print or wait.
fn keeps_no_memory(body: impl FnOnce() -> Check) -> Check {
    let exec = amiga_sys::exec_base();
    // An allocation that cannot succeed makes Exec expunge what is closed, so that
    // a body that runs out of memory on purpose frees nothing that was counted.
    let safe = amiga_sys::Exec::open(37).map_err(|error| error.to_string())?;
    let free = || {
        let none = safe.AllocMem(0x7FFF_FFF0, t::MEMF_ANY);
        debug_assert!(none.is_none());
        // Spare nodes are kept for owners to come, not given back.
        amiga_sys::exit::release_spares();
        // SAFETY: AvailMem takes any requirements.
        unsafe { amiga_sys::exec::AvailMem(exec, t::MEMF_ANY) }
    };
    // SAFETY: Forbid is paired with Permit.
    let (before, result, after) = unsafe {
        amiga_sys::exec::Forbid(exec);
        let before = free();
        let result = body();
        let after = free();
        amiga_sys::exec::Permit(exec);
        (before, result, after)
    };
    result?;
    if before != after {
        return Err(format!("{} bytes were not given back", before as i64 - after as i64));
    }
    Ok(())
}

/// Counts the pixels of the bitmap that are not pen 0, inside and outside a rectangle.
fn count(gfx: &Graphics, rp: &RastPort, inside: t::Rectangle) -> Result<(u32, u32), String> {
    let (mut within, mut without) = (0, 0);
    for y in 0..TALL {
        for x in 0..WIDE {
            if gfx.ReadPixel(rp, x, y).ok_or("ReadPixel failed inside the bitmap")? != 0 {
                if x >= inside.MinX && x <= inside.MaxX && y >= inside.MinY && y <= inside.MaxY { within += 1 } else { without += 1 }
            }
        }
    }
    Ok((within, without))
}

const ALL: t::Rectangle = t::Rectangle { MinX: 0, MinY: 0, MaxX: WIDE - 1, MaxY: TALL - 1 };

/// What `BltBitMap` returned for one plane masked in; printed after the
/// memory check, which must not print.
static MASKED_PLANES: core::sync::atomic::AtomicI32 = core::sync::atomic::AtomicI32::new(0);

fn drawing(gfx: &Graphics) -> Check {
    let topaz = gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz 8")?;
    let bitmap = gfx.InitBitMap(2, WIDE as u16, TALL as u16).ok_or("InitBitMap failed")?;
    let rp = gfx.InitRastPort(&bitmap).ok_or("InitRastPort failed")?;
    ensure!(count(gfx, &rp, ALL)? == (0, 0));
    ensure!(rp.position() == (0, 0));
    // The default font InitRastPort sets is not held open, so it is not kept: no font, no text.
    // SAFETY: the RastPort's own field.
    ensure!(unsafe { (*rp.as_raw().as_ptr()).Font }.is_null());
    ensure!(!gfx.Text(&rp, b"AB") && gfx.TextLength(&rp, b"AB").is_none() && gfx.TextExtent(&rp, b"AB").is_none() && gfx.AskSoftStyle(&rp) == 0 && rp.position() == (0, 0));

    // Pixels: inside the bitmap or refused.
    gfx.SetAPen(&rp, 3);
    ensure!(gfx.WritePixel(&rp, 5, 5) && gfx.ReadPixel(&rp, 5, 5) == Some(3));
    ensure!(gfx.WritePixel(&rp, WIDE - 1, TALL - 1) && gfx.ReadPixel(&rp, WIDE - 1, TALL - 1) == Some(3));
    for (x, y) in [(WIDE, 0), (0, TALL), (-1, 0), (0, -1), (i16::MAX, i16::MAX), (i16::MIN, i16::MIN)] {
        ensure!(!gfx.WritePixel(&rp, x, y) && gfx.ReadPixel(&rp, x, y).is_none());
    }
    ensure!(count(gfx, &rp, ALL)? == (2, 0));

    // Rectangles: ordered and inside, or refused.
    ensure!(gfx.RectFill(&rp, 10, 10, 20, 20));
    ensure!(gfx.ReadPixel(&rp, 10, 10) == Some(3) && gfx.ReadPixel(&rp, 20, 20) == Some(3));
    ensure!(gfx.ReadPixel(&rp, 9, 10) == Some(0) && gfx.ReadPixel(&rp, 21, 20) == Some(0));
    ensure!(!gfx.RectFill(&rp, 20, 20, 10, 10) && !gfx.RectFill(&rp, 0, 0, WIDE, TALL - 1));
    ensure!(!gfx.RectFill(&rp, -1, 0, 5, 5) && !gfx.RectFill(&rp, 0, 0, 5, TALL));
    ensure!(!gfx.RectFill(&rp, i16::MIN, i16::MIN, i16::MAX, i16::MAX));
    ensure!(count(gfx, &rp, ALL)? == (2 + 121, 0));
    ensure!(gfx.RectFill(&rp, 0, 0, WIDE - 1, TALL - 1));
    ensure!(count(gfx, &rp, ALL)?.0 == WIDE as u32 * TALL as u32);
    gfx.SetRast(&rp, 0);
    ensure!(count(gfx, &rp, ALL)? == (0, 0));
    gfx.SetRast(&rp, 2);
    ensure!(gfx.ReadPixel(&rp, 33, 17) == Some(2));
    ensure!(gfx.EraseRect(&rp, 0, 0, WIDE - 1, TALL - 1) && count(gfx, &rp, ALL)? == (0, 0));
    ensure!(!gfx.EraseRect(&rp, 0, 0, WIDE, TALL - 1) && !gfx.EraseRect(&rp, 5, 5, 4, 5));

    // Lines: both ends inside, or refused with the pen where it was.
    gfx.Move(&rp, 0, 0);
    ensure!(gfx.Draw(&rp, WIDE - 1, TALL - 1) && rp.position() == (WIDE - 1, TALL - 1));
    ensure!(gfx.ReadPixel(&rp, 0, 0) == Some(3) && gfx.ReadPixel(&rp, WIDE - 1, TALL - 1) == Some(3));
    ensure!(!gfx.Draw(&rp, WIDE, TALL - 1) && !gfx.Draw(&rp, 0, -1) && rp.position() == (WIDE - 1, TALL - 1));
    gfx.Move(&rp, -5, -5);
    ensure!(!gfx.Draw(&rp, 10, 10) && rp.position() == (-5, -5));
    gfx.Move(&rp, 1, 1);
    ensure!(gfx.PolyDraw(&rp, &[[5, 1], [5, 5], [1, 5]]) && rp.position() == (1, 5));
    ensure!(gfx.ReadPixel(&rp, 5, 3) == Some(3) && gfx.ReadPixel(&rp, 3, 5) == Some(3));
    ensure!(gfx.PolyDraw(&rp, &[]) && !gfx.PolyDraw(&rp, &[[5, 1], [WIDE, 1]]) && rp.position() == (1, 5));
    gfx.SetRast(&rp, 0);
    ensure!(gfx.DrawEllipse(&rp, 32, 16, 10, 5));
    ensure!(gfx.ReadPixel(&rp, 42, 16) == Some(3) && gfx.ReadPixel(&rp, 22, 16) == Some(3) && gfx.ReadPixel(&rp, 32, 11) == Some(3));
    ensure!(gfx.ReadPixel(&rp, 32, 16) == Some(0));
    ensure!(!gfx.DrawEllipse(&rp, 32, 16, 0, 5) && !gfx.DrawEllipse(&rp, 32, 16, 5, -1));
    ensure!(!gfx.DrawEllipse(&rp, 32, 16, 32, 5) && !gfx.DrawEllipse(&rp, i16::MAX, 16, i16::MAX, 5));
    ensure!(gfx.DrawEllipse(&rp, 32, 16, 31, 15));
    // A radius too large for 32-bit error terms is refused wherever the ellipse lies.
    ensure!(!gfx.DrawEllipse(&rp, 32, 16, 513, 512) && !gfx.DrawEllipse(&rp, 32, 16, 1, 11586) && !gfx.DrawEllipse(&rp, 32, 16, i16::MAX, i16::MAX));

    // Text: wholly inside, or refused with the pen where it was.
    gfx.SetRast(&rp, 0);
    ensure!(gfx.SetFont(&rp, &topaz));
    gfx.SetDrMd(&rp, t::JAM1 as u8);
    let extent = gfx.TextExtent(&rp, b"AB").ok_or("TextExtent failed")?;
    ensure!(extent.te_Width == 16 && extent.te_Height == 8);
    ensure!((extent.te_Extent.MinX, extent.te_Extent.MinY, extent.te_Extent.MaxX, extent.te_Extent.MaxY) == (0, -6, 15, 1));
    ensure!(gfx.TextLength(&rp, b"AB") == Some(16) && gfx.TextLength(&rp, b"") == Some(0));
    gfx.Move(&rp, 0, 6);
    ensure!(gfx.Text(&rp, b"AB") && rp.position() == (16, 6));
    let cell = t::Rectangle { MinX: 0, MinY: 0, MaxX: 15, MaxY: 7 };
    let (lit, outside) = count(gfx, &rp, cell)?;
    ensure!(lit > 10 && outside == 0);
    ensure!(gfx.Text(&rp, b"") && rp.position() == (16, 6));
    gfx.Move(&rp, WIDE - 16, TALL - 2);
    ensure!(gfx.Text(&rp, b"AB") && rp.position() == (WIDE, TALL - 2));
    for (x, y) in [(WIDE - 15, 6), (0, 5), (0, TALL - 1), (-1, 6), (i16::MAX, 6), (i16::MIN, i16::MIN)] {
        gfx.Move(&rp, x, y);
        ensure!(!gfx.Text(&rp, b"AB") && rp.position() == (x, y));
    }
    gfx.Move(&rp, 0, 6);
    let long = vec![b'A'; 5000];
    ensure!(!gfx.Text(&rp, &long) && gfx.TextLength(&rp, &long).is_none() && gfx.TextExtent(&rp, &long).is_none());
    ensure!(!gfx.Text(&rp, &long[..9]) && gfx.Text(&rp, &long[..8]) && rp.position() == (64, 6));
    ensure!(gfx.TextLength(&rp, &long[..3000]) == Some(24000));
    // Characters the font does not have draw its substitute glyph.
    gfx.Move(&rp, 0, 20);
    ensure!(gfx.Text(&rp, &[0, 1, 31, 127, 128, 159, 255]));

    // Algorithmic styles widen the text, and the check follows.
    let soft = gfx.AskSoftStyle(&rp);
    ensure!(soft & t::FSF_BOLD != 0 && soft & t::FSF_ITALIC != 0 && soft & t::FSF_UNDERLINED != 0);
    ensure!(gfx.SetSoftStyle(&rp, t::FSF_BOLD, soft) & t::FSF_BOLD != 0);
    let bold = gfx.TextExtent(&rp, b"AB").ok_or("TextExtent failed")?;
    ensure!(bold.te_Extent.MaxX == 16);
    gfx.Move(&rp, WIDE - 16, 6);
    ensure!(!gfx.Text(&rp, b"AB"));
    gfx.Move(&rp, WIDE - 17, 6);
    ensure!(gfx.Text(&rp, b"AB"));
    ensure!(gfx.SetSoftStyle(&rp, t::FSF_BOLD | t::FSF_ITALIC | t::FSF_UNDERLINED, u32::MAX) & 7 == 7);
    gfx.SetRast(&rp, 0);
    let slanted = gfx.TextExtent(&rp, b"AB").ok_or("TextExtent failed")?.te_Extent;
    gfx.Move(&rp, 20, 16);
    ensure!(gfx.Text(&rp, b"AB"));
    let reach = t::Rectangle { MinX: 20 + slanted.MinX, MinY: 16 + slanted.MinY, MaxX: 20 + slanted.MaxX, MaxY: 16 + slanted.MaxY };
    let (lit, outside) = count(gfx, &rp, reach)?;
    ensure!(lit > 10 && outside == 0);
    gfx.Move(&rp, -slanted.MinX, 6);
    ensure!(gfx.Text(&rp, b"AB"));
    gfx.Move(&rp, WIDE - 1 - slanted.MaxX, 6);
    ensure!(gfx.Text(&rp, b"AB"));
    gfx.Move(&rp, WIDE - slanted.MaxX, 6);
    ensure!(!gfx.Text(&rp, b"AB"));
    ensure!(gfx.SetSoftStyle(&rp, 0, u32::MAX) & 7 == 0);
    ensure!(gfx.FontExtent(&topaz).te_Height == 8 && gfx.FontExtent(&topaz).te_Width == 8);

    // Scrolling: the rectangle is ordered and inside, any distance.
    gfx.SetRast(&rp, 0);
    gfx.SetBPen(&rp, 0);
    ensure!(gfx.WritePixel(&rp, 10, 10));
    ensure!(gfx.ScrollRaster(&rp, 3, 2, 0, 0, WIDE - 1, TALL - 1));
    ensure!(gfx.ReadPixel(&rp, 7, 8) == Some(3) && count(gfx, &rp, ALL)? == (1, 0));
    ensure!(gfx.ScrollRaster(&rp, -3, -2, 4, 4, 20, 20) && gfx.ReadPixel(&rp, 10, 10) == Some(3));
    ensure!(!gfx.ScrollRaster(&rp, 1, 1, 0, 0, WIDE, TALL - 1) && !gfx.ScrollRaster(&rp, 1, 1, 9, 9, 8, 9) && !gfx.ScrollRaster(&rp, 1, 1, -1, 0, 9, 9));
    ensure!(count(gfx, &rp, ALL)? == (1, 0));
    ensure!(gfx.ScrollRaster(&rp, 0, 0, 0, 0, WIDE - 1, TALL - 1) && count(gfx, &rp, ALL)? == (1, 0));
    // A distance of a whole side or more is refused.
    ensure!(!gfx.ScrollRaster(&rp, i16::MIN, i16::MAX, 0, 0, WIDE - 1, TALL - 1) && !gfx.ScrollRaster(&rp, WIDE, 0, 0, 0, WIDE - 1, TALL - 1) && !gfx.ScrollRaster(&rp, 0, -TALL, 0, 0, WIDE - 1, TALL - 1));
    ensure!(count(gfx, &rp, ALL)? == (1, 0));
    ensure!(gfx.ScrollRaster(&rp, WIDE - 1, TALL - 1, 0, 0, WIDE - 1, TALL - 1) && count(gfx, &rp, ALL)? == (0, 0));

    // Blits: every rectangle inside its bitmap, or refused.
    let second = gfx.InitBitMap(2, WIDE as u16, TALL as u16).ok_or("InitBitMap failed")?;
    let rp2 = gfx.InitRastPort(&second).ok_or("InitRastPort failed")?;
    ensure!(gfx.RectFill(&rp, 0, 0, 7, 7));
    ensure!(gfx.BltBitMap(&bitmap, 0, 0, &second, 0, 0, WIDE, TALL, 0xC0, 0xFF) == Some(2));
    ensure!(count(gfx, &rp2, t::Rectangle { MinX: 0, MinY: 0, MaxX: 7, MaxY: 7 })? == (64, 0));
    // With one plane masked in, the emulated blitter reports one plane and Miggy1200 another count.
    let masked = gfx.BltBitMap(&bitmap, 0, 0, &second, 0, 0, WIDE, TALL, 0xC0, 0x01);
    MASKED_PLANES.store(masked.map_or(-1, |planes| planes as i32), core::sync::atomic::Ordering::Relaxed);
    ensure!(masked.is_some());
    // Within one bitmap, overlapping to the right on the same rows.
    ensure!(gfx.BltBitMap(&bitmap, 0, 0, &bitmap, 4, 0, 8, 8, 0xC0, 0xFF) == Some(2));
    ensure!(count(gfx, &rp, t::Rectangle { MinX: 0, MinY: 0, MaxX: 11, MaxY: 7 })? == (96, 0));
    for (x, y, wide, tall) in [(1, 0, WIDE, TALL), (0, 1, WIDE, TALL), (-1, 0, 8, 8), (0, -1, 8, 8), (0, 0, 0, 8), (0, 0, 8, 0), (0, 0, -8, 8), (i16::MAX, 0, 2, 2), (0, 0, i16::MAX, i16::MAX)] {
        ensure!(gfx.BltBitMap(&bitmap, x, y, &second, 0, 0, wide, tall, 0xC0, 0xFF).is_none());
        ensure!(gfx.BltBitMap(&bitmap, 0, 0, &second, x, y, wide, tall, 0xC0, 0xFF).is_none());
        ensure!(!gfx.BltBitMapRastPort(&bitmap, x, y, &rp2, 0, 0, wide, tall, 0xC0) && !gfx.BltBitMapRastPort(&bitmap, 0, 0, &rp2, x, y, wide, tall, 0xC0));
        ensure!(!gfx.ClipBlit(&rp, x, y, &rp2, 0, 0, wide, tall, 0xC0) && !gfx.ClipBlit(&rp, 0, 0, &rp2, x, y, wide, tall, 0xC0));
    }
    ensure!(count(gfx, &rp2, t::Rectangle { MinX: 0, MinY: 0, MaxX: 7, MaxY: 7 })? == (64, 0));
    // An inverted copy sets what was clear.
    gfx.SetRast(&rp2, 0);
    ensure!(gfx.BltBitMapRastPort(&bitmap, 0, 0, &rp2, 0, 0, WIDE, TALL, 0x30));
    ensure!(count(gfx, &rp2, ALL)?.0 == WIDE as u32 * TALL as u32 - 96);
    gfx.SetRast(&rp2, 0);
    ensure!(gfx.ClipBlit(&rp, 0, 0, &rp2, WIDE - 12, TALL - 8, 12, 8, 0xC0));
    ensure!(count(gfx, &rp2, t::Rectangle { MinX: WIDE - 12, MinY: TALL - 8, MaxX: WIDE - 1, MaxY: TALL - 1 })? == (96, 0));
    ensure!(gfx.ClipBlit(&rp2, WIDE - 12, TALL - 8, &rp2, 0, 0, 12, 8, 0xC0) && gfx.ReadPixel(&rp2, 11, 7) == Some(3));

    // Guards give the raw objects and take them back.
    // SAFETY: the RastPort is freed below, after the guard that borrows it.
    let raw = unsafe { rp2.into_raw() };
    // SAFETY: the RastPort was just given up and is still set up over `second`.
    let borrowed = unsafe { RastPort::from_raw(gfx, raw) };
    ensure!(borrowed.as_raw() == raw && gfx.ReadPixel(&borrowed, 11, 7) == Some(3));
    // A borrowed RastPort outlives its guard, so no font is lent to it.
    // SAFETY: the RastPort's own field.
    ensure!(!gfx.SetFont(&borrowed, &topaz) && unsafe { (*raw.as_ptr()).Font }.is_null() && !gfx.Text(&borrowed, b"AB"));
    drop(borrowed);
    // SAFETY: InitRastPort allocated it with AllocVec and nothing uses it now.
    unsafe { amiga_sys::exec::FreeVec(amiga_sys::exec_base(), raw.as_ptr().cast()) };
    // SAFETY: the bitmap's own fields.
    ensure!(unsafe { (*bitmap.as_raw().as_ptr()).Depth } == 2 && unsafe { (*bitmap.as_raw().as_ptr()).Rows } == TALL as u16);
    Ok(())
}

/// A font with a spacing table but no proportional flag is not fixed width
/// to the text vectors: before V47 `Text` allows for the error of `TextExtent`.
fn tabled_font(gfx: &Graphics) -> Check {
    let topaz = gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz 8")?;
    // SAFETY: topaz is open.
    let mut copy = unsafe { std::ptr::read(topaz.as_raw().as_ptr()) };
    ensure!(copy.tf_CharSpace.is_null() && copy.tf_CharKern.is_null() && copy.tf_Flags as u32 & t::FPF_PROPORTIONAL == 0);
    let mut spacing = [8i16; 257];
    // One wider character, to tell the ends of a text apart.
    spacing[usize::from(b'W' - copy.tf_LoChar)] = 12;
    copy.tf_CharSpace = spacing.as_mut_ptr().cast();
    // The copy has no extension of its own yet (`tf_Extension`).
    copy.tf_Message.mn_ReplyPort = std::ptr::null_mut();
    copy.tf_Style &= !(t::FSF_TAGGED as u8);
    let raw = NonNull::from(&mut copy);
    // SAFETY: a complete font that shares the glyphs of topaz, which stays open; it
    // is never closed: the guard is given up below.
    let font = unsafe { amiga_sys::graphics::TextFont::from_raw(gfx, raw) }.ok_or("no memory")?;
    let result = (|| {
        let bitmap = gfx.InitBitMap(1, WIDE as u16, TALL as u16).ok_or("InitBitMap failed")?;
        let rp = gfx.InitRastPort(&bitmap).ok_or("InitRastPort failed")?;
        ensure!(gfx.SetFont(&rp, &font));
        let extent = gfx.TextExtent(&rp, b"AB").ok_or("TextExtent failed")?.te_Extent;
        ensure!((-1..=1).contains(&extent.MinX) && (14..=16).contains(&extent.MaxX));
        let margin = (gfx.version() < 47) as i16;
        let (left, right) = (margin - extent.MinX, WIDE - 1 - extent.MaxX - margin);
        for (x, fits) in [(left, true), (left - 1, false), (right, true), (right + 1, false)] {
            gfx.Move(&rp, x, 6);
            ensure!(gfx.Text(&rp, b"AB") == fits);
        }
        // What was drawn is where a fixed-width font draws it.
        ensure!(gfx.RectFill(&rp, 0, 0, WIDE - 1, TALL - 1));
        gfx.SetAPen(&rp, 0);
        gfx.SetDrMd(&rp, t::JAM1 as u8);
        gfx.Move(&rp, 8, 6);
        ensure!(gfx.Text(&rp, b"AB"));
        gfx.SetAPen(&rp, 1);
        ensure!(gfx.RectFill(&rp, 8, 0, 23, 7) && count(gfx, &rp, ALL)?.0 == WIDE as u32 * TALL as u32);
        // What fits 28 pixels, counted from each end: "iiW" is 28 wide, "WW" 24 and "iWW" 32.
        let ruler = gfx.InitRastPort(None).ok_or("InitRastPort failed")?;
        ensure!(gfx.SetFont(&ruler, &font) && gfx.TextLength(&ruler, b"iiWW") == Some(40));
        let forward = gfx.TextFit(&ruler, b"iiWW", None, 1, 28, 8).ok_or("TextFit failed")?;
        let backward = gfx.TextFit(&ruler, b"iiWW", None, -1, 28, 8).ok_or("TextFit failed")?;
        println!("ndk: graphics TextFit in 28 pixels of 8, 8, 12, 12: {} forwards ({} wide), {} backwards ({} wide)", forward.0, forward.1.te_Width, backward.0, backward.1.te_Width);
        if gfx.version() >= 39 {
            ensure!((forward.0, forward.1.te_Width, backward.0, backward.1.te_Width) == (3, 28, 2, 24));
        } else {
            // V37 gives one character too few for a proportional font, as the Autodoc notes.
            ensure!((2..=3).contains(&forward.0) && (1..=2).contains(&backward.0));
        }
        Ok((extent.MinX, extent.MaxX))
    })();
    // SAFETY: the copy is not a font OpenFont opened: it must never be closed.
    let _ = unsafe { font.into_raw() };
    // SAFETY: no RastPort uses the copy any more; this frees the extension SetFont built for it.
    unsafe { amiga_sys::graphics::StripFont(gfx.as_raw(), raw.as_ptr()) };
    let (left, right) = result?;
    println!("ndk: graphics font with a spacing table: extent of 16 pixels is {left} to {right}");
    Ok(())
}

/// A rectangle operation with no memory left: from V41 the region is
/// unchanged, before that it is poisoned and never touched again.
/// Text measured on a RastPort that has no bitmap, pixels read as an array,
/// the system's default font, and a bitmap from a V39 handle that is gone.
fn measuring(gfx: &Graphics) -> Result<(i32, Option<u32>, Option<u32>), String> {
    let topaz = gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz 8")?;
    let ruler = gfx.InitRastPort(None).ok_or("InitRastPort failed")?;
    // No font yet: nothing to measure with.
    ensure!(gfx.TextLength(&ruler, b"hello").is_none() && gfx.TextExtent(&ruler, b"hello").is_none() && gfx.TextFit(&ruler, b"hello", None, 1, 100, 8).is_none());
    ensure!(gfx.SetFont(&ruler, &topaz));
    ensure!(gfx.TextLength(&ruler, b"hello") == Some(40) && gfx.TextLength(&ruler, b"") == Some(0));
    let extent = gfx.TextExtent(&ruler, b"hello").ok_or("TextExtent failed")?;
    ensure!(extent.te_Width == 40 && extent.te_Height == 8 && extent.te_Extent.MinX == 0 && extent.te_Extent.MaxX == 39);
    let (fits, fitted) = gfx.TextFit(&ruler, b"cut to a column", None, 1, 60, 8).ok_or("TextFit failed")?;
    ensure!(fits == 7 && fitted.te_Width == 56 && gfx.TextFit(&ruler, b"cut to a column", None, -1, 60, 8).map(|(fits, _)| fits) == Some(7));
    // Nothing fits a space lower than the font; all of a short text fits a wide one.
    ensure!(gfx.TextFit(&ruler, b"cut", None, 1, 60, 7).map(|(fits, _)| fits) == Some(0) && gfx.TextFit(&ruler, b"cut", None, 1, 32767, 32767).map(|(fits, _)| fits) == Some(3));
    ensure!(gfx.TextFit(&ruler, b"", None, 1, 60, 8).map(|(fits, extent)| (fits, extent.te_Width)) == Some((0, 0)));
    // An extent to stay inside. What counts as inside it is the ROM's own: the Autodoc does not say, and
    // the versions differ (the check prints what each gives). It never adds characters.
    let within = t::TextExtent { te_Width: 24, te_Height: 8, te_Extent: t::Rectangle { MinX: 0, MinY: -6, MaxX: 23, MaxY: 1 } };
    let inside = gfx.TextFit(&ruler, b"cut to a column", Some(&within), 1, 60, 8).map(|(fits, _)| fits);
    let roomier = t::TextExtent { te_Width: 25, te_Height: 8, te_Extent: t::Rectangle { MinX: 0, MinY: -6, MaxX: 24, MaxY: 1 } };
    let inside_roomier = gfx.TextFit(&ruler, b"cut to a column", Some(&roomier), 1, 60, 8).map(|(fits, _)| fits);
    ensure!(inside.is_some_and(|fits| fits <= 3) && inside_roomier.is_some_and(|fits| fits <= 3) && inside <= inside_roomier);
    if gfx.version() >= 47 {
        ensure!(inside == Some(2) && inside_roomier == Some(3));
    }
    // Refused: another direction, sizes that are negative as words.
    for (direction, wide, tall) in [(0, 60, 8), (2, 60, 8), (-2, 60, 8), (1, 0x8000, 8), (1, 60, 0xFFFF)] {
        ensure!(gfx.TextFit(&ruler, b"cut", None, direction, wide, tall).is_none());
    }
    // It measures and nothing else: there is no bitmap to draw into or read.
    gfx.Move(&ruler, 0, 6);
    ensure!(!gfx.Text(&ruler, b"x") && !gfx.WritePixel(&ruler, 0, 0) && !gfx.RectFill(&ruler, 0, 0, 1, 1) && !gfx.Draw(&ruler, 4, 4) && gfx.ReadPixel(&ruler, 0, 0).is_none());
    gfx.SetRast(&ruler, 1);
    let source = gfx.InitBitMap(2, 64, 16).ok_or("InitBitMap failed")?;
    let rp = gfx.InitRastPort(&source).ok_or("InitRastPort failed")?;
    ensure!(!gfx.ClipBlit(&ruler, 0, 0, &rp, 0, 0, 4, 4, 0xC0) && !gfx.ClipBlit(&rp, 0, 0, &ruler, 0, 0, 4, 4, 0xC0) && !gfx.BltBitMapRastPort(&source, 0, 0, &ruler, 0, 0, 4, 4, 0xC0));

    // Pens as an array: each row takes the width rounded up to 16 bytes.
    for (x, y, pen) in [(5, 2, 3), (0, 0, 1), (9, 3, 2), (20, 1, 3)] {
        gfx.SetAPen(&rp, pen);
        ensure!(gfx.WritePixel(&rp, x, y));
    }
    let scratch = gfx.InitBitMap(2, 32, 1).ok_or("InitBitMap failed")?;
    let temprp = gfx.InitRastPort(&scratch).ok_or("InitRastPort failed")?;
    let mut pens = [0xEEu8; 16 * 4 + 16];
    let read = gfx.ReadPixelArray8(&rp, 0, 0, 9, 3, &mut pens[..64], &temprp).ok_or("ReadPixelArray8 refused")?;
    ensure!(pens[2 * 16 + 5] == 3 && pens[0] == 1 && pens[3 * 16 + 9] == 2 && pens[1] == 0 && pens[64..] == [0xEE; 16]);
    // A rectangle that does not start at the origin, 17 wide: rows of 32 bytes.
    let mut wide = [0xEEu8; 32 * 2 + 16];
    ensure!(gfx.ReadPixelArray8(&rp, 4, 1, 20, 2, &mut wide[..64], &temprp).is_some() && wide[16] == 3 && wide[32 + 1] == 3 && wide[0] == 0 && wide[64..] == [0xEE; 16]);
    // Refused with nothing read: a short array, a rectangle that is reversed or outside, a scratch RastPort
    // that is the source, too narrow, of another depth, or without a bitmap.
    let mut untouched = [0xEEu8; 64];
    let (narrow, shallow) = (gfx.InitBitMap(2, 16, 1).ok_or("InitBitMap failed")?, gfx.InitBitMap(1, 32, 1).ok_or("InitBitMap failed")?);
    let (narrow_rp, shallow_rp) = (gfx.InitRastPort(&narrow).ok_or("InitRastPort failed")?, gfx.InitRastPort(&shallow).ok_or("InitRastPort failed")?);
    ensure!(gfx.ReadPixelArray8(&rp, 0, 0, 9, 3, &mut untouched[..63], &temprp).is_none() && gfx.ReadPixelArray8(&rp, 9, 0, 0, 3, &mut untouched, &temprp).is_none());
    ensure!(gfx.ReadPixelArray8(&rp, 0, 0, 64, 0, &mut untouched, &temprp).is_none() && gfx.ReadPixelArray8(&rp, 0, 0, 9, 16, &mut untouched, &temprp).is_none());
    ensure!(gfx.ReadPixelArray8(&rp, 0, 0, 9, 0, &mut untouched, &rp).is_none() && gfx.ReadPixelArray8(&rp, 0, 0, 16, 0, &mut untouched, &narrow_rp).is_none());
    ensure!(gfx.ReadPixelArray8(&rp, 0, 0, 9, 0, &mut untouched, &shallow_rp).is_none() && gfx.ReadPixelArray8(&rp, 0, 0, 9, 0, &mut untouched, &ruler).is_none());
    ensure!(gfx.ReadPixelArray8(&ruler, 0, 0, 9, 0, &mut untouched, &temprp).is_none() && untouched == [0xEE; 64]);

    // The system's default font, by name and size: it opens, and is the font GfxBase names.
    let default = amiga_sys::graphics::FontAttr::default_font(gfx).ok_or("no default font")?;
    ensure!(!default.ta_Name().is_empty() && default.ta_Name().to_bytes().len() < amiga_sys::graphics::MAXFONTNAME && default.ta_YSize > 0);
    let opened = gfx.OpenFont(default.ta_Name(), default.ta_YSize, default.ta_Style, default.ta_Flags).ok_or("the default font does not open")?;
    // SAFETY: GfxBase is open; one pointer is read, and compared only.
    ensure!(opened.as_raw().as_ptr() == unsafe { (*gfx.as_raw()).DefaultFont });

    // A bitmap from a V39 handle that is gone: it borrows the library.
    fn through_level(gfx: &Graphics) -> Option<BitMap<'_>> {
        gfx.v39()?.AllocBitMap(32, 8, 2, t::BMF_CLEAR, None)
    }
    if gfx.version() >= 39 {
        let bitmap = through_level(gfx).ok_or("AllocBitMap failed")?;
        let rp = gfx.InitRastPort(&bitmap).ok_or("InitRastPort failed")?;
        gfx.SetAPen(&rp, 2);
        ensure!(gfx.WritePixel(&rp, 31, 7) && gfx.ReadPixel(&rp, 31, 7) == Some(2) && bitmap.depth() == 2 && bitmap.height() == 8 && !bitmap.is_read_only());
    } else {
        ensure!(through_level(gfx).is_none());
    }
    Ok((read, inside, inside_roomier))
}

fn starved_region(gfx: &Graphics) -> Check {
    let exec = amiga_sys::exec_base();
    let edges = |region: &amiga_sys::graphics::Region| (region.bounds().MinX, region.bounds().MinY, region.bounds().MaxX, region.bounds().MaxY);
    let square = |from: i16, to: i16| t::Rectangle { MinX: from, MinY: from, MaxX: to, MaxY: to };
    let nothing = t::Rectangle { MinX: 5, MinY: 5, MaxX: 4, MaxY: 9 };
    let mut region = gfx.NewRegion().ok_or("NewRegion failed")?;
    let mut other = gfx.NewRegion().ok_or("NewRegion failed")?;
    ensure!(gfx.OrRectRegion(&mut region, &square(0, 9)) && gfx.OrRectRegion(&mut other, &square(0, 9)));
    let mut held = [(std::ptr::null_mut::<u8>(), 0u32); 512];
    let mut blocks = 0;
    // SAFETY: Forbid is paired with Permit; every block taken is given back with
    // its size before Permit, and nothing in between prints or waits.
    let (full, failed) = unsafe {
        amiga_sys::exec::Forbid(exec);
        while blocks < held.len() {
            let largest = amiga_sys::exec::AvailMem(exec, t::MEMF_LARGEST);
            let block = if largest < 8 { std::ptr::null_mut() } else { amiga_sys::exec::AllocMem(exec, largest, t::MEMF_ANY) };
            if block.is_null() {
                break;
            }
            held[blocks] = (block.cast(), largest);
            blocks += 1;
        }
        let full = amiga_sys::exec::AvailMem(exec, t::MEMF_LARGEST) < 8;
        let failed = full && !gfx.XorRectRegion(&mut region, &square(5, 14));
        for (block, size) in &held[..blocks] {
            amiga_sys::exec::FreeMem(exec, block.cast(), *size);
        }
        amiga_sys::exec::Permit(exec);
        (full, failed)
    };
    println!("ndk: graphics starved region: memory {}, operation {}", if full { "used up" } else { "not used up" }, if failed { "failed" } else { "did not fail" });
    if !failed {
        ensure!(!region.is_poisoned());
    } else if gfx.version() > 40 {
        ensure!(!region.is_poisoned() && gfx.XorRectRegion(&mut region, &square(0, 9)) && region.is_empty());
    } else {
        // Poisoned: nothing reads or changes its rectangles again, and it is leaked when dropped.
        ensure!(region.is_poisoned());
        ensure!(!gfx.OrRectRegion(&mut region, &square(0, 1)) && !gfx.XorRectRegion(&mut region, &square(0, 1)) && !gfx.ClearRectRegion(&mut region, &square(0, 1)));
        ensure!(!gfx.OrRectRegion(&mut region, &nothing) && !gfx.AndRectRegion(&mut region, &nothing) && !gfx.AndRectRegion(&mut region, &square(0, 1)) && !gfx.ClearRegion(&mut region));
        ensure!(!gfx.OrRegionRegion(&region, &mut other) && !gfx.AndRegionRegion(&region, &mut other) && !gfx.XorRegionRegion(&region, &mut other));
        ensure!(!gfx.OrRegionRegion(&other, &mut region) && !gfx.AndRegionRegion(&other, &mut region) && !gfx.XorRegionRegion(&other, &mut region));
        ensure!(!other.is_poisoned() && edges(&other) == (0, 0, 9, 9));
    }
    Ok(())
}

fn bitmaps(gfx: &Graphics) -> Check {
    ensure!(gfx.InitBitMap(0, 64, 64).is_none() && gfx.InitBitMap(-1, 64, 64).is_none() && gfx.InitBitMap(9, 64, 64).is_none());
    ensure!(gfx.InitBitMap(1, 0, 64).is_none() && gfx.InitBitMap(1, 64, 0).is_none());
    ensure!(gfx.InitBitMap(1, 32753, 1).is_none() && gfx.InitBitMap(1, 1, 32768).is_none() && gfx.InitBitMap(1, u16::MAX, u16::MAX).is_none());
    // Too large for memory: the planes already allocated are given back.
    ensure!(gfx.InitBitMap(8, 32752, 32767).is_none());
    for _ in 0..32 {
        let bitmap = gfx.InitBitMap(8, 320, 256).ok_or("InitBitMap failed")?;
        ensure!(gfx.InitRastPort(&bitmap).is_some());
    }
    let single = gfx.InitBitMap(1, 1, 1).ok_or("InitBitMap failed")?;
    let rp = gfx.InitRastPort(&single).ok_or("InitRastPort failed")?;
    ensure!(gfx.WritePixel(&rp, 0, 0) && gfx.ReadPixel(&rp, 0, 0) == Some(1) && gfx.ReadPixel(&rp, 15, 0) == Some(0) && !gfx.WritePixel(&rp, 16, 0));
    drop(rp);
    // The planes, written by the processor and read by the blitter, and back.
    let mut planar = gfx.InitBitMap(3, 40, 5).ok_or("InitBitMap failed")?;
    let stride = planar.bytes_per_row();
    ensure!(stride == 6);
    {
        let planes = planar.planes_mut().ok_or("planes_mut refused an InitBitMap bitmap")?;
        ensure!(planes[..3].iter().all(|plane| plane.len() == 30 && plane.iter().all(|&byte| byte == 0)) && planes[3..].iter().all(|plane| plane.is_empty()));
        let [first, _, third, ..] = planes;
        // Pen 5 at (9, 2) and pen 1 at (39, 4).
        first[2 * stride + 1] = 0x40;
        third[2 * stride + 1] = 0x40;
        first[4 * stride + 4] = 0x01;
    }
    {
        let rp = gfx.InitRastPort(&planar).ok_or("InitRastPort failed")?;
        ensure!(gfx.ReadPixel(&rp, 9, 2) == Some(5) && gfx.ReadPixel(&rp, 39, 4) == Some(1) && gfx.ReadPixel(&rp, 8, 2) == Some(0));
        gfx.SetAPen(&rp, 6);
        ensure!(gfx.RectFill(&rp, 16, 0, 31, 0));
    }
    let [first, second, third, ..] = planar.planes_mut().ok_or("planes_mut refused")?;
    ensure!(first[2..4] == [0, 0] && second[2..4] == [0xFF, 0xFF] && third[2..4] == [0xFF, 0xFF] && second[stride + 2] == 0);
    Ok(())
}

fn newer(gfx: &Graphics) -> Check {
    let Some(v39) = gfx.v39() else {
        println!("ndk: graphics V39 skipped");
        return Ok(());
    };
    keeps_no_memory(|| {
        let bitmap = v39.AllocBitMap(WIDE as u32, TALL as u32, 3, t::BMF_CLEAR, None).ok_or("AllocBitMap failed")?;
        ensure!(v39.GetBitMapAttr(&bitmap, t::BMA_DEPTH) == 3 && v39.GetBitMapAttr(&bitmap, t::BMA_HEIGHT) == TALL as u32);
        let wide = v39.GetBitMapAttr(&bitmap, t::BMA_WIDTH);
        ensure!(wide >= WIDE as u32 && wide <= WIDE as u32 + 63);
        ensure!(v39.GetBitMapAttr(&bitmap, t::BMA_FLAGS) & t::BMF_STANDARD != 0 && v39.GetBitMapAttr(&bitmap, 999) == 0);
        for (wide, tall, depth, flags) in [(0, 8, 1, 0), (8, 0, 1, 0), (8, 8, 0, 0), (8, 8, 9, 0), (8, 8, 1, t::BMF_MINPLANES), (8, 8, 1, 0x8000_0000), (32753, 8, 1, 0), (8, 32768, 1, 0), (u32::MAX, u32::MAX, u32::MAX, 0)] {
            ensure!(v39.AllocBitMap(wide, tall, depth, flags, None).is_none());
        }
        ensure!(v39.AllocBitMap(32752, 32767, 8, 0, None).is_none());
        let friend = v39.AllocBitMap(16, 16, 8, t::BMF_CLEAR | t::BMF_DISPLAYABLE | t::BMF_INTERLEAVED, Some(&bitmap)).ok_or("AllocBitMap with a friend failed")?;
        ensure!(v39.GetBitMapAttr(&friend, t::BMA_DEPTH) == 8);

        let rp = gfx.InitRastPort(&bitmap).ok_or("InitRastPort failed")?;
        ensure!(v39.GetAPen(&rp) == 255 && v39.GetBPen(&rp) == 0 && v39.GetDrMd(&rp) == t::JAM2);
        v39.SetABPenDrMd(&rp, 5, 2, t::JAM1);
        ensure!(v39.GetAPen(&rp) == 5 && v39.GetBPen(&rp) == 2 && v39.GetDrMd(&rp) == t::JAM1);
        gfx.SetAPen(&rp, 6);
        ensure!(v39.GetAPen(&rp) == 6);
        let outline = v39.SetOutlinePen(&rp, 4);
        ensure!(v39.GetOutlinePen(&rp) == 4 && v39.SetOutlinePen(&rp, outline) == 4);
        ensure!(v39.SetWriteMask(&rp, 0xFF));
        v39.SetMaxPen(&rp, 7);
        ensure!(gfx.WritePixel(&rp, 3, 3) && gfx.ReadPixel(&rp, 3, 3) == Some(6));
        ensure!(v39.ScrollRasterBF(&rp, 1, 1, 0, 0, WIDE - 1, TALL - 1) && gfx.ReadPixel(&rp, 2, 2) == Some(6) && gfx.ReadPixel(&rp, 3, 3) == Some(0));
        ensure!(!v39.ScrollRasterBF(&rp, 1, 1, 0, 0, wide as i16, TALL - 1) && !v39.ScrollRasterBF(&rp, 1, 1, 5, 5, 4, 4));
        ensure!(gfx.BltBitMapRastPort(&friend, 0, 0, &rp, 0, 0, 16, 16, 0xC0) && gfx.ReadPixel(&rp, 2, 2) == Some(0));

        if let Some(v40) = gfx.v40() {
            let pixels = [1, 2, 3, 4, 9, 5, 6, 7, 0];
            ensure!(v40.WriteChunkyPixels(&rp, 10, 10, 13, 11, &pixels, 5));
            ensure!(gfx.ReadPixel(&rp, 10, 10) == Some(1) && gfx.ReadPixel(&rp, 13, 10) == Some(4) && gfx.ReadPixel(&rp, 10, 11) == Some(5) && gfx.ReadPixel(&rp, 13, 11) == Some(0));
            ensure!(gfx.ReadPixel(&rp, 14, 10) == Some(0) && gfx.ReadPixel(&rp, 9, 11) == Some(0));
            ensure!(!v40.WriteChunkyPixels(&rp, 10, 10, 13, 11, &pixels[..8], 5) && !v40.WriteChunkyPixels(&rp, 10, 10, 13, 11, &pixels, 3));
            ensure!(!v40.WriteChunkyPixels(&rp, 13, 10, 10, 11, &pixels, 5) && !v40.WriteChunkyPixels(&rp, 10, 11, 13, 10, &pixels, 5));
            ensure!(!v40.WriteChunkyPixels(&rp, 0, 0, wide as u16, 0, &[0; 256], 128) && !v40.WriteChunkyPixels(&rp, 0, TALL as u16, 0, TALL as u16, &pixels, 1));
            ensure!(!v40.WriteChunkyPixels(&rp, u16::MAX, u16::MAX, u16::MAX, u16::MAX, &pixels, usize::MAX));
            ensure!(v40.WriteChunkyPixels(&rp, WIDE as u16 - 1, TALL as u16 - 1, WIDE as u16 - 1, TALL as u16 - 1, &[7], 1) && gfx.ReadPixel(&rp, WIDE - 1, TALL - 1) == Some(7));
        }
        drop(rp);
        v39.FreeBitMap(friend);
        // A bitmap given up and taken back is freed once.
        // SAFETY: the next line takes it back.
        let raw = unsafe { bitmap.into_raw() };
        // SAFETY: AllocBitMap returned it and nothing else frees it.
        drop(unsafe { BitMap::from_raw(gfx, raw) });
        Ok(())
    })?;

    // The best mode for a size every Amiga displays, and lists that are refused.
    let low = v39.BestModeIDA(&Tags::new().tag(t::BIDTAG_NominalWidth, 320u32).tag(t::BIDTAG_NominalHeight, 200u32).tag(t::BIDTAG_Depth, 2u32));
    ensure!(low != INVALID && !gfx.FindDisplayInfo(low).is_null());
    ensure!(v39.BestModeIDA(&Tags::new().tag(t::TAG_IGNORE, 1u32)) != INVALID);
    for refused in [
        Tags::new().tag(t::BIDTAG_ViewPort, 0x0BAD_0BADu32),
        Tags::new().tag(t::BIDTAG_NominalWidth, 0u32),
        Tags::new().tag(t::BIDTAG_DesiredHeight, 0x10000u32),
        Tags::new().tag(t::BIDTAG_Depth, 256u32),
        Tags::new().tag(t::BIDTAG_GfxPrivate, 1u32),
        // A source mode the database does not have is not passed on.
        Tags::new().tag(t::BIDTAG_SourceID, 0xDEAD_BEEFu32),
        Tags::new().tag(t::BIDTAG_NominalWidth, 320u32).tag(t::BIDTAG_SourceID, INVALID),
        Tags::new().tag(t::WA_Title, c"not for this vector"),
        Tags::new().tag(t::TAG_SKIP, 1u32),
        Tags::new().more(&Tags::new()),
    ] {
        ensure!(v39.BestModeIDA(&refused) == INVALID);
    }
    // Numbers no mode has: no match, and no harm.
    for (tag, value) in [(t::BIDTAG_Depth, 255u32), (t::BIDTAG_RedBits, 255), (t::BIDTAG_DIPFMustHave, u32::MAX), (t::BIDTAG_MonitorID, 0xDEAD_0000)] {
        ensure!(v39.BestModeIDA(&Tags::new().tag(tag, value)) == INVALID);
    }
    for (tag, value) in [(t::BIDTAG_SourceID, low), (t::BIDTAG_DIPFMustNotHave, u32::MAX), (t::BIDTAG_NominalWidth, 0xFFFF), (t::BIDTAG_DesiredWidth, 1)] {
        let _ = v39.BestModeIDA(&Tags::new().tag(tag, value).tag(t::BIDTAG_NominalHeight, 1u32));
    }
    Ok(())
}

/// A RastPort with a layer, as a window has: the layer clips, so nothing is refused.
fn layered(gfx: &Graphics) -> Check {
    let exec = amiga_sys::exec_base();
    // SAFETY: the name is NUL-terminated; the library is closed below.
    let layers = unsafe { amiga_sys::exec::OpenLibrary(exec, c"layers.library".as_ptr().cast(), 37) };
    if layers.is_null() {
        println!("ndk: graphics layers skipped");
        return Ok(());
    }
    let layers_base: amiga_sys::layers::Base = layers.cast();
    let topaz = gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz 8")?;
    let nine = gfx.OpenFont(c"topaz.font", 9, 0, 0).ok_or("no topaz 9")?;
    let bitmap = gfx.InitBitMap(2, WIDE as u16, TALL as u16).ok_or("InitBitMap failed")?;
    let source = gfx.InitBitMap(2, WIDE as u16, TALL as u16).ok_or("InitBitMap failed")?;
    let whole = gfx.InitRastPort(&bitmap).ok_or("InitRastPort failed")?;
    let filled = gfx.InitRastPort(&source).ok_or("InitRastPort failed")?;
    gfx.SetRast(&filled, 3);
    let area = t::Rectangle { MinX: 8, MinY: 4, MaxX: 39, MaxY: 19 };
    // SAFETY: the layer is made over a live bitmap and deleted before it; its
    // RastPort is borrowed only in between.
    let result = unsafe {
        let info = amiga_sys::layers::NewLayerInfo(layers_base);
        let layer = if info.is_null() { std::ptr::null_mut() } else {
            amiga_sys::layers::CreateUpfrontLayer(layers_base, info, bitmap.as_raw().as_ptr(), area.MinX as i32, area.MinY as i32, area.MaxX as i32, area.MaxY as i32, t::LAYERSIMPLE as i32, std::ptr::null_mut())
        };
        let result = match NonNull::new(layer) {
            None => Err("no layer".to_string()),
            Some(layer) => {
                let raw = NonNull::new((*layer.as_ptr()).rp).ok_or("layer without RastPort")?;
                // The font of a RastPort that is not the guard's own is set with the raw
                // vector, and stays open until the layer is deleted.
                amiga_sys::graphics::SetFont(gfx.as_raw(), raw.as_ptr(), topaz.as_raw().as_ptr());
                let result = clipped(gfx, &RastPort::from_raw(gfx, raw), &whole, &source, &nine, area);
                let kept = (*raw.as_ptr()).Font == topaz.as_raw().as_ptr();
                amiga_sys::layers::DeleteLayer(layers_base, 0, layer.as_ptr());
                result.and_then(|()| if kept { Ok(()) } else { Err("the font of a borrowed RastPort was changed".to_string()) })
            }
        };
        if !info.is_null() {
            amiga_sys::layers::DisposeLayerInfo(layers_base, info);
        }
        amiga_sys::exec::CloseLibrary(exec, layers);
        result
    };
    result
}

fn clipped<'a>(gfx: &Graphics, rp: &RastPort<'a>, whole: &RastPort, source: &BitMap, other: &'a amiga_sys::graphics::TextFont<'a>, area: t::Rectangle) -> Check {
    let size = (area.MaxX - area.MinX + 1) as u32 * (area.MaxY - area.MinY + 1) as u32;
    // The vectors add the layer's position, and the limit holds for the sum too.
    let (far_x, far_y) = (8191 - area.MinX, 8191 - area.MinY);
    gfx.SetAPen(rp, 1);
    gfx.SetBPen(rp, 0);
    // Coordinates are the layer's: its top left is (0, 0).
    ensure!(gfx.WritePixel(rp, 0, 0) && gfx.ReadPixel(whole, area.MinX, area.MinY) == Some(1) && gfx.ReadPixel(rp, 0, 0) == Some(1));
    ensure!(!gfx.WritePixel(rp, 1000, 1000) && !gfx.WritePixel(rp, -1, 0) && gfx.ReadPixel(rp, 32, 0).is_none());
    // Coordinates so far apart that 16 bits cannot hold twice the distance are refused.
    ensure!(!gfx.RectFill(rp, i16::MIN, i16::MIN, i16::MAX, i16::MAX) && !gfx.RectFill(rp, 0, 0, 8192, 5) && !gfx.RectFill(rp, -8193, 0, 5, 5) && count(gfx, whole, area)? == (1, 0));
    ensure!(!gfx.RectFill(rp, -8192, -8192, 8191, 8191) && !gfx.RectFill(rp, 0, 0, far_x + 1, 5) && !gfx.RectFill(rp, 0, 0, 5, far_y + 1) && count(gfx, whole, area)? == (1, 0));
    ensure!(gfx.RectFill(rp, -8192, -8192, far_x, far_y) && count(gfx, whole, area)? == (size, 0));
    ensure!(gfx.RectFill(rp, -100, -100, 1000, 1000) && gfx.RectFill(rp, 31, 15, 31, 15) && !gfx.RectFill(rp, 5, 5, 4, 5));
    gfx.SetRast(rp, 0);
    ensure!(count(gfx, whole, area)? == (0, 0));
    for (from, to) in [((-8192, -8192), (far_x, far_y)), ((far_x, -8192), (-8192, far_y)), ((-1000, 5), (1000, 5)), ((5, -1000), (5, 1000)), ((100, 100), (200, 200))] {
        gfx.Move(rp, from.0, from.1);
        ensure!(gfx.Draw(rp, to.0, to.1) && rp.position() == to);
    }
    for (from, to) in [((i16::MIN, i16::MIN), (i16::MAX, i16::MAX)), ((0, 0), (8192, 0)), ((0, -8193), (0, 0)), ((0, 0), (far_x + 1, 0)), ((0, far_y + 1), (0, 0))] {
        gfx.Move(rp, from.0, from.1);
        ensure!(!gfx.Draw(rp, to.0, to.1) && rp.position() == from);
    }
    ensure!(gfx.ReadPixel(rp, 0, 5) == Some(1) && gfx.ReadPixel(rp, 31, 5) == Some(1) && gfx.ReadPixel(rp, 5, 0) == Some(1) && gfx.ReadPixel(rp, 5, 15) == Some(1));
    gfx.Move(rp, 0, 0);
    ensure!(gfx.PolyDraw(rp, &[[-50, -50], [500, 7], [far_x, -8192], [-8192, far_y]]) && !gfx.PolyDraw(rp, &[[1, 1], [i16::MAX, i16::MIN]]) && !gfx.PolyDraw(rp, &[[1, 1], [far_x + 1, 1]]));
    ensure!(gfx.DrawEllipse(rp, 16, 8, 100, 100) && gfx.DrawEllipse(rp, 16, 8, 20, 10) && gfx.DrawEllipse(rp, -5, -5, 12, 12));
    // Radii whose products fit the 32-bit error terms with room to spare, and the first that do not.
    ensure!(gfx.DrawEllipse(rp, 16, 8, 512, 512) && gfx.DrawEllipse(rp, 16, 8, 8000, 2) && gfx.DrawEllipse(rp, 16, 8, 1, 8000));
    ensure!(!gfx.DrawEllipse(rp, 16, 8, 513, 512) && !gfx.DrawEllipse(rp, 16, 8, 512, 513) && !gfx.DrawEllipse(rp, 16, 8, 8000, 8000) && !gfx.DrawEllipse(rp, 16, 8, 8000, 3));
    ensure!(!gfx.DrawEllipse(rp, i16::MAX, 0, 1, 1) && !gfx.DrawEllipse(rp, 0, i16::MIN, 1, 1) && !gfx.DrawEllipse(rp, 0, 0, 0, 0) && !gfx.DrawEllipse(rp, 16, 8, 8176, 5));
    ensure!(count(gfx, whole, area)?.1 == 0);

    // SAFETY: the RastPort's own field.
    let font = unsafe { (*rp.as_raw().as_ptr()).Font };
    // SAFETY: as above.
    ensure!(!gfx.SetFont(rp, other) && unsafe { (*rp.as_raw().as_ptr()).Font } == font);
    gfx.SetRast(rp, 0);
    for (x, y) in [(-4, 6), (28, 6), (0, -2), (0, 18), (-1000, 6), (1000, 1000), (-8000, 6), (7000, -8000)] {
        gfx.Move(rp, x, y);
        ensure!(gfx.Text(rp, b"clipped text, far longer than the layer is wide"));
    }
    for (x, y) in [(i16::MAX - 100, 6), (i16::MIN, i16::MIN), (i16::MIN + 100, 6), (8150, 6), (0, 8191)] {
        gfx.Move(rp, x, y);
        ensure!(!gfx.Text(rp, b"clipped text, far longer than the layer is wide") && rp.position() == (x, y));
    }
    let (lit, outside) = count(gfx, whole, area)?;
    ensure!(lit > 50 && outside == 0);
    let long = vec![b'W'; 2100];
    gfx.Move(rp, -8000, 6);
    ensure!(gfx.Text(rp, &long[..2000]) && rp.position() == (8000, 6));
    gfx.Move(rp, -8000, 6);
    ensure!(!gfx.Text(rp, &long) && rp.position() == (-8000, 6));

    gfx.SetRast(rp, 1);
    ensure!(gfx.ScrollRaster(rp, 1, 1, 0, 0, 31, 15) && gfx.ReadPixel(rp, 31, 15) == Some(0) && gfx.ReadPixel(rp, 30, 14) == Some(1));
    // The rectangle is cut down to the layer, 32 by 16; a whole side or more is refused.
    ensure!(!gfx.ScrollRaster(rp, i16::MIN, i16::MAX, -50, -50, 500, 500) && !gfx.ScrollRaster(rp, 32, 0, -50, -50, 500, 500) && !gfx.ScrollRaster(rp, 0, 16, 0, 0, 31, 15));
    ensure!(!gfx.ScrollRaster(rp, 1, 1, 32, 0, 500, 15) && !gfx.ScrollRaster(rp, 1, 1, -50, -50, -1, 5) && !gfx.ScrollRaster(rp, 1, 1, i16::MIN, i16::MIN, i16::MAX, i16::MAX));
    ensure!(gfx.ReadPixel(rp, 31, 15) == Some(0) && gfx.ReadPixel(rp, 30, 14) == Some(1) && gfx.ReadPixel(rp, 0, 0) == Some(1));
    ensure!(!gfx.ScrollRaster(rp, 5, -5, -8192, -8192, 8191, 8191) && gfx.ScrollRaster(rp, 5, -5, -8192, -8192, far_x, far_y) && gfx.ScrollRaster(rp, 31, -15, -50, -50, 500, 500));
    ensure!(gfx.ScrollRaster(rp, -3, 3, -8, -4, 12, 6) && !gfx.ScrollRaster(rp, 1, 1, 9, 9, 8, 9));
    ensure!(!gfx.EraseRect(rp, i16::MIN, i16::MIN, i16::MAX, i16::MAX) && !gfx.EraseRect(rp, -8192, -8192, 8191, 8191) && gfx.EraseRect(rp, -8192, -8192, far_x, far_y) && count(gfx, whole, area)? == (0, 0));

    ensure!(gfx.BltBitMapRastPort(source, 0, 0, rp, -10, -10, WIDE, TALL, 0xC0));
    ensure!(count(gfx, whole, area)? == (size, 0));
    gfx.SetRast(rp, 0);
    ensure!(gfx.BltBitMapRastPort(source, 0, 0, rp, 30, 14, WIDE, TALL, 0xC0) && count(gfx, whole, area)? == (4, 0));
    ensure!(gfx.BltBitMapRastPort(source, 0, 0, rp, -8192, -8192, WIDE, TALL, 0xC0) && gfx.BltBitMapRastPort(source, 0, 0, rp, far_x + 1 - WIDE, far_y + 1 - TALL, WIDE, TALL, 0xC0) && !gfx.BltBitMapRastPort(source, 0, 0, rp, far_x + 2 - WIDE, 0, WIDE, TALL, 0xC0));
    ensure!(!gfx.BltBitMapRastPort(source, 0, 0, rp, 8193 - WIDE, 0, WIDE, TALL, 0xC0) && !gfx.BltBitMapRastPort(source, 0, 0, rp, i16::MIN, 0, WIDE, TALL, 0xC0) && !gfx.BltBitMapRastPort(source, 1, 0, rp, 0, 0, WIDE, TALL, 0xC0));
    ensure!(count(gfx, whole, area)? == (4, 0));
    ensure!(gfx.ClipBlit(rp, 30, 14, rp, 0, 0, 2, 2, 0xC0) && gfx.ReadPixel(rp, 1, 1) == Some(3));
    ensure!(gfx.ClipBlit(rp, -5, -5, rp, 20, 10, 30, 30, 0xC0) && gfx.ClipBlit(rp, 0, 0, whole, 0, 0, 2, 2, 0xC0) && gfx.ReadPixel(whole, 1, 1) == Some(3));
    ensure!(gfx.ClipBlit(whole, 0, 0, rp, -1, -1, 3, 3, 0xC0) && !gfx.ClipBlit(whole, -1, 0, rp, 0, 0, 3, 3, 0xC0) && !gfx.ClipBlit(rp, i16::MIN, 0, rp, 0, 0, 3, 3, 0xC0));
    if let Some(v39) = gfx.v39() {
        ensure!(!v39.ScrollRasterBF(rp, i16::MAX, i16::MIN, -8192, -8192, 8191, 8191) && v39.ScrollRasterBF(rp, -31, 15, -8192, -8192, far_x, far_y) && !v39.ScrollRasterBF(rp, -31, 15, -8192, -8192, far_x, far_y + 1));
        if let Some(v40) = gfx.v40() {
            ensure!(v40.WriteChunkyPixels(rp, 30, 14, 33, 17, &[2; 16], 4) && gfx.ReadPixel(rp, 31, 15) == Some(2));
            ensure!(v40.WriteChunkyPixels(rp, 1000, 1000, 1001, 1001, &[2; 16], 4) && !v40.WriteChunkyPixels(rp, 0, 0, 0x2000, 0, &[2; 0x2001], 0x2001));
        }
    }
    gfx.SetRast(whole, 0);
    Ok(())
}

fn regions(gfx: &Graphics) -> Check {
    let edges = |region: &amiga_sys::graphics::Region| (region.bounds().MinX, region.bounds().MinY, region.bounds().MaxX, region.bounds().MaxY);
    let square = |from: i16, to: i16| t::Rectangle { MinX: from, MinY: from, MaxX: to, MaxY: to };
    let nothing = t::Rectangle { MinX: 5, MinY: 5, MaxX: 4, MaxY: 9 };
    let mut region = gfx.NewRegion().ok_or("NewRegion failed")?;
    ensure!(region.is_empty());
    ensure!(gfx.OrRectRegion(&mut region, &square(0, 9)) && !region.is_empty() && edges(&region) == (0, 0, 9, 9));
    ensure!(gfx.OrRectRegion(&mut region, &nothing) && gfx.XorRectRegion(&mut region, &nothing) && gfx.ClearRectRegion(&mut region, &nothing));
    ensure!(edges(&region) == (0, 0, 9, 9));
    // The vector reports failure from V41 only; before, the method does not call it.
    let reports = gfx.version() > 40;
    ensure!(gfx.AndRectRegion(&mut region, &square(5, 20)) == reports);
    if reports {
        ensure!(edges(&region) == (5, 5, 9, 9));
    } else {
        ensure!(edges(&region) == (0, 0, 9, 9));
        ensure!(gfx.ClearRectRegion(&mut region, &t::Rectangle { MinX: 0, MinY: 0, MaxX: 9, MaxY: 4 }) && gfx.ClearRectRegion(&mut region, &t::Rectangle { MinX: 0, MinY: 5, MaxX: 4, MaxY: 9 }));
    }
    // V47 leaves `bounds` at (5, 7, 9, 11) here: it holds the region, no more is promised.
    ensure!(gfx.ClearRectRegion(&mut region, &t::Rectangle { MinX: 5, MinY: 5, MaxX: 9, MaxY: 6 }) && !region.is_empty());
    ensure!(region.bounds().MinX <= 5 && region.bounds().MinY <= 7 && region.bounds().MaxX >= 9 && region.bounds().MaxY >= 9);
    ensure!(gfx.XorRectRegion(&mut region, &t::Rectangle { MinX: 5, MinY: 7, MaxX: 9, MaxY: 9 }) && region.is_empty());
    ensure!(gfx.OrRectRegion(&mut region, &t::Rectangle { MinX: i16::MIN, MinY: i16::MIN, MaxX: i16::MAX, MaxY: i16::MAX }) && edges(&region) == (i16::MIN, i16::MIN, i16::MAX, i16::MAX));
    ensure!(gfx.AndRectRegion(&mut region, &nothing) && region.is_empty() && !region.is_poisoned());
    if reports {
        ensure!(gfx.OrRectRegion(&mut region, &square(0, 9)) && gfx.AndRectRegion(&mut region, &square(20, 29)) && region.is_empty());
        ensure!(gfx.OrRectRegion(&mut region, &square(0, 9)) && gfx.AndRectRegion(&mut region, &square(-5, 30)) && edges(&region) == (0, 0, 9, 9));
        ensure!(gfx.AndRectRegion(&mut region, &square(9, 9)) && edges(&region) == (9, 9, 9, 9) && gfx.ClearRegion(&mut region));
    }

    let mut other = gfx.NewRegion().ok_or("NewRegion failed")?;
    ensure!(gfx.OrRectRegion(&mut region, &square(0, 9)) && gfx.OrRectRegion(&mut other, &square(5, 14)));
    ensure!(gfx.OrRegionRegion(&region, &mut other) && edges(&other) == (0, 0, 14, 14));
    ensure!(gfx.AndRegionRegion(&region, &mut other) && edges(&other) == (0, 0, 9, 9));
    ensure!(gfx.XorRegionRegion(&region, &mut other) && other.is_empty());
    ensure!(gfx.AndRegionRegion(&region, &mut other) && other.is_empty() && gfx.XorRegionRegion(&other, &mut region) && edges(&region) == (0, 0, 9, 9));
    ensure!(gfx.ClearRegion(&mut region) && region.is_empty());
    gfx.DisposeRegion(region);
    // A region given up and taken back is disposed of once, with its rectangles.
    ensure!(gfx.OrRectRegion(&mut other, &square(1, 2)) && gfx.OrRectRegion(&mut other, &square(4, 5)));
    // SAFETY: the next line takes it back.
    let raw = unsafe { other.into_raw() };
    // SAFETY: NewRegion returned it and nothing else uses it.
    let again = unsafe { amiga_sys::graphics::Region::from_raw(gfx, raw) }.ok_or("no memory")?;
    ensure!(again.as_raw() == raw && edges(&again) == (1, 1, 5, 5) && !again.is_poisoned());
    Ok(())
}

fn fonts(gfx: &Graphics) -> Check {
    let topaz = gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz 8")?;
    // SAFETY: the font is open.
    let accessors = || unsafe { (*topaz.as_raw().as_ptr()).tf_Accessors };
    // SAFETY: the font is open.
    ensure!(unsafe { (*topaz.as_raw().as_ptr()).tf_YSize } == 8);
    let before = accessors();
    let again = gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz 8")?;
    ensure!(again.as_raw() == topaz.as_raw() && accessors() == before + 1);
    gfx.CloseFont(again);
    ensure!(accessors() == before);
    drop(gfx.OpenFont(c"topaz.font", 8, 0, 0));
    ensure!(accessors() == before);
    // SAFETY: the font is taken back below.
    let kept = unsafe { gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz 8")?.into_raw() };
    ensure!(accessors() == before + 1);
    // SAFETY: the opening given up is taken back and closed once.
    drop(unsafe { amiga_sys::graphics::TextFont::from_raw(gfx, kept) });
    ensure!(accessors() == before);
    // The tagged style bit is not passed on: nothing follows the TextAttr.
    ensure!(gfx.OpenFont(c"topaz.font", 8, t::FSF_TAGGED as u8, 0).is_some_and(|font| font.as_raw() == topaz.as_raw()));
    // Every style and flag bit at once: whatever is found is a font, closed again.
    drop(gfx.OpenFont(c"topaz.font", 9, 0xFF, 0xFF));
    ensure!(accessors() == before);
    let nine = gfx.OpenFont(c"topaz.font", 9, 0, 0).ok_or("no topaz 9")?;
    // SAFETY: the font is open.
    ensure!(unsafe { (*nine.as_raw().as_ptr()).tf_YSize } == 9);
    // Sizes not in memory: a nearer font or none, closed again either way.
    drop((gfx.OpenFont(c"topaz.font", 60, 0, 0), gfx.OpenFont(c"topaz.font", 0, 0, 0), gfx.OpenFont(c"topaz.font", u16::MAX, 0, 0)));
    ensure!(accessors() == before);
    ensure!(gfx.OpenFont(c"no-such.font", 8, 0, 0).is_none() && gfx.OpenFont(c"", 8, 0, 0).is_none());
    let extent = gfx.FontExtent(&nine);
    ensure!(extent.te_Height == 9 && extent.te_Extent.MinY < 0 && extent.te_Extent.MaxY >= 0);
    Ok(())
}

fn rasters_and_colours(gfx: &Graphics) -> Check {
    let raster = gfx.AllocRaster(320, 200).ok_or("AllocRaster failed")?;
    ensure!(raster.len() == 8000 && !raster.is_empty());
    // SAFETY: the plane is 8000 bytes long.
    unsafe {
        raster.as_ptr().write(0x5A);
        raster.as_ptr().add(7999).write(0xA5);
    }
    gfx.FreeRaster(raster);
    ensure!(gfx.AllocRaster(1, 1).is_some_and(|plane| plane.len() == 2) && gfx.AllocRaster(17, 3).is_some_and(|plane| plane.len() == 12));
    ensure!(gfx.AllocRaster(0, 5).is_none() && gfx.AllocRaster(5, 0).is_none() && gfx.AllocRaster(u16::MAX, u16::MAX).is_none());
    // SAFETY: the plane is freed below.
    let kept = unsafe { gfx.AllocRaster(64, 64).ok_or("AllocRaster failed")?.into_raw() };
    // SAFETY: the plane given up is freed once with its size.
    unsafe { amiga_sys::graphics::FreeRaster(gfx.as_raw(), kept, 64, 64) };

    let cm = gfx.GetColorMap(32).ok_or("GetColorMap failed")?;
    ensure!(cm.len() == 32 && !cm.is_empty());
    ensure!(gfx.SetRGB4CM(&cm, 5, 15, 8, 1) && gfx.GetRGB4(&cm, 5) == Some(0xF81));
    ensure!(gfx.SetRGB4CM(&cm, 31, 1, 2, 3) && gfx.GetRGB4(&cm, 31) == Some(0x123) && gfx.SetRGB4CM(&cm, 0, 0, 0, 0) && gfx.GetRGB4(&cm, 0) == Some(0));
    ensure!(!gfx.SetRGB4CM(&cm, 32, 1, 1, 1) && !gfx.SetRGB4CM(&cm, -1, 1, 1, 1) && !gfx.SetRGB4CM(&cm, 5, 16, 0, 0) && !gfx.SetRGB4CM(&cm, 5, 0, 0, 255));
    ensure!(gfx.GetRGB4(&cm, 5) == Some(0xF81) && gfx.GetRGB4(&cm, 32).is_none() && gfx.GetRGB4(&cm, -1).is_none() && gfx.GetRGB4(&cm, i32::MAX).is_none());
    ensure!(gfx.GetColorMap(0).is_none() && gfx.GetColorMap(-1).is_none() && gfx.GetColorMap(257).is_none() && gfx.GetColorMap(i32::MIN).is_none());
    ensure!(gfx.GetColorMap(1).is_some_and(|one| one.len() == 1) && gfx.GetColorMap(256).is_some_and(|all| all.len() == 256));
    if let Some(v39) = gfx.v39() {
        ensure!(v39.SetRGB32CM(&cm, 6, 0xFFFF_FFFF, 0x8000_0000, 0) && !v39.SetRGB32CM(&cm, 32, 0, 0, 0) && !v39.SetRGB32CM(&cm, u32::MAX, 0, 0, 0));
        let mut table = [[1u32; 3]; 2];
        ensure!(v39.GetRGB32(&cm, 5, &mut table));
        ensure!(table[0].map(|part| part >> 28) == [0xF, 0x8, 0x1] && table[1].map(|part| part >> 28) == [0xF, 0x8, 0x0]);
        ensure!(gfx.GetRGB4(&cm, 6) == Some(0xF80));
        ensure!(v39.GetRGB32(&cm, 30, &mut table) && !v39.GetRGB32(&cm, 31, &mut table) && !v39.GetRGB32(&cm, u32::MAX, &mut table));
        ensure!(v39.GetRGB32(&cm, 32, &mut []) && !v39.GetRGB32(&cm, 33, &mut []));
        ensure!(v39.FindColor(&cm, 0xFFFF_FFFF, 0x8888_8888, 0x1111_1111, 31) == 5 && v39.FindColor(&cm, 0xFFFF_FFFF, 0x8888_8888, 0x1111_1111, 4) < 5);
        let (near, black) = (v39.FindColor(&cm, 0x1111_1111, 0x2222_2222, 0x3333_3333, i32::MAX), v39.FindColor(&cm, 0, 0, 0, -1));
        if !(0..32).contains(&near) || !(0..32).contains(&black) {
            return Err(format!("line {}: FindColor gave pens {near} and {black} in a map of 32", line!()));
        }
        // No palette sharing on a colour map of one's own: no pens, and no harm.
        ensure!(v39.ObtainPen(&cm, None, 0, 0, 0, 0).is_none() && v39.ObtainPen(&cm, Some(3), 0, 0, 0, t::PEN_EXCLUSIVE).is_none());
        ensure!(v39.ObtainBestPenA(&cm, 0, 0, 0, Precision::Exact, true).is_none() && v39.ObtainBestPenA(&cm, 0, 0, 0, Precision::Gui, false).is_none());
    }
    if let Some(v39) = gfx.v39() {
        // AllocBitMap's planes may be interleaved: the processor does not get them.
        let mut allocated = v39.AllocBitMap(32, 4, 2, t::BMF_INTERLEAVED, None).ok_or("AllocBitMap failed")?;
        ensure!(allocated.planes_mut().is_none());
    }
    // A colour map given up and taken back is freed once.
    // SAFETY: the next line takes it back.
    let raw = unsafe { cm.into_raw() };
    // SAFETY: GetColorMap returned it and nothing else frees it.
    let again = unsafe { amiga_sys::graphics::ColorMap::from_raw(gfx, raw) }.ok_or("no memory")?;
    ensure!(again.as_raw() == raw && gfx.GetRGB4(&again, 5) == Some(0xF81));
    gfx.FreeColorMap(again);
    Ok(())
}

/// Pens of a colour map that shares its palette, as a screen's does.
fn pens(gfx: &Graphics) -> Check {
    let Some(v39) = gfx.v39() else { return Ok(()) };
    let bitmap = gfx.InitBitMap(3, WIDE as u16, TALL as u16).ok_or("InitBitMap failed")?;
    // SAFETY: zero is valid for both structures.
    let (mut vp, mut ras) = unsafe { (std::mem::zeroed::<t::ViewPort>(), std::mem::zeroed::<t::RasInfo>()) };
    let cm = gfx.GetColorMap(32).ok_or("GetColorMap failed")?;
    // SAFETY: a ViewPort that is never displayed, with a bitmap and this colour
    // map, outlives the colour map whose palette sharing is attached to it.
    unsafe {
        amiga_sys::graphics::InitVPort(gfx.as_raw(), &mut vp);
        ras.BitMap = bitmap.as_raw().as_ptr();
        vp.RasInfo = &mut ras;
        vp.ColorMap = cm.as_raw().as_ptr();
        vp.DWidth = WIDE;
        vp.DHeight = TALL;
        if amiga_sys::graphics::AttachPalExtra(gfx.as_raw(), cm.as_raw().as_ptr(), &mut vp) != 0 {
            return Err("AttachPalExtra failed".to_string());
        }
    }
    // SAFETY: AttachPalExtra succeeded; the structure lives as long as the colour map.
    let free = || unsafe { (*(*cm.as_raw().as_ptr()).PalExtra).pe_NFree };
    let all = free();
    ensure!(all > 0);
    let none = t::PEN_NO_SETCOLOR;
    let first = v39.ObtainPen(&cm, None, 0, 0, 0, t::PEN_EXCLUSIVE | none).ok_or("no pen")?;
    ensure!(first.number() < 32 && free() == all - 1);
    // An exclusive pen cannot be obtained again, by number or as a shared colour.
    ensure!(v39.ObtainPen(&cm, Some(first.number()), 0, 0, 0, none).is_none() && free() == all - 1);
    let wanted = if first.number() == 3 { 4 } else { 3 };
    let second = v39.ObtainPen(&cm, Some(wanted), 0, 0, 0, none).ok_or("no pen by number")?;
    ensure!(second.number() == wanted && free() == all - 2);
    // ObtainPen gives free entries only: not one already obtained, even shared.
    ensure!(v39.ObtainPen(&cm, Some(wanted), 0, 0, 0, none).is_none() && free() == all - 2);
    drop(second);
    ensure!(free() == all - 1);
    ensure!(v39.ObtainPen(&cm, Some(32), 0, 0, 0, none).is_none() && v39.ObtainPen(&cm, Some(u32::MAX - 1), 0, 0, 0, none).is_none());
    ensure!(v39.ObtainPen(&cm, None, 0, 0, 0, 4).is_none() && v39.ObtainPen(&cm, None, 0, 0, 0, u32::MAX).is_none() && free() == all - 1);
    // SAFETY: the pen is released below.
    let kept = unsafe { v39.ObtainPen(&cm, None, 0, 0, 0, none).ok_or("no pen")?.into_raw() };
    ensure!(free() == all - 2);
    // SAFETY: the pen given up is released once.
    unsafe { amiga_sys::graphics::ReleasePen(gfx.as_raw(), cm.as_raw().as_ptr(), kept) };
    v39.ReleasePen(first);
    ensure!(free() == all);
    // The best pen for a colour: found or allocated, shared, and released.
    let best = v39.ObtainBestPenA(&cm, 0xFFFF_FFFF, 0, 0, Precision::Exact, false).ok_or("no best pen")?;
    let same = v39.ObtainBestPenA(&cm, 0xFFFF_FFFF, 0, 0, Precision::Exact, true).ok_or("no best pen again")?;
    ensure!(best.number() == same.number() && best.number() < 32 && free() == all - 1);
    ensure!(gfx.GetRGB4(&cm, best.number() as i32) == Some(0xF00));
    for precision in [Precision::Image, Precision::Icon, Precision::Gui] {
        ensure!(v39.ObtainBestPenA(&cm, 0x1234_5678, 0x9ABC_DEF0, 0x0FED_CBA9, precision, false).is_some());
    }
    drop((best, same));
    ensure!(free() == all);
    drop(cm);
    Ok(())
}

/// `LoadRGB4` on a screen of this program's own, opened behind the others.
fn screen_colours(gfx: &Graphics) -> Check {
    let Ok(intuition) = amiga_sys::Intuition::open(37) else { return Ok(()) };
    let screen = intuition
        .OpenScreenTagList(&[amiga_sys::intuition::ScreenTag::Depth(2), amiga_sys::intuition::ScreenTag::Behind(true), amiga_sys::intuition::ScreenTag::Quiet(true)])
        .map_err(|code| format!("OpenScreenTagList failed: {code}"))?;
    let map = screen.color_map(gfx).ok_or("the screen has no colour map")?;
    let entries = map.len();
    ensure!(entries >= 4);
    ensure!(gfx.LoadRGB4(&screen, &[0x000, 0xFFF, 0xF00, 0x00F]));
    ensure!((0..4).map(|entry| gfx.GetRGB4(&map, entry)).eq([0x000, 0xFFF, 0xF00, 0x00F].map(Some)));
    ensure!(gfx.LoadRGB4(&screen, &[0x123]) && gfx.GetRGB4(&map, 0) == Some(0x123) && gfx.GetRGB4(&map, 1) == Some(0xFFF));
    ensure!(gfx.LoadRGB4(&screen, &[]) && gfx.GetRGB4(&map, 0) == Some(0x123) && gfx.GetRGB4(&map, 1) == Some(0xFFF));
    // More words than the colour map has entries: nothing changes.
    ensure!(!gfx.LoadRGB4(&screen, &vec![0x456; entries + 1]) && gfx.GetRGB4(&map, 0) == Some(0x123));
    println!("ndk: graphics LoadRGB4 on a screen with {entries} colour map entries");
    drop(map);
    intuition.CloseScreen(screen).map_err(|_| "CloseScreen failed")?;
    Ok(())
}

fn database(gfx: &Graphics) -> Check {
    ensure!(gfx.NextDisplayInfo(INVALID) != INVALID);
    let (mut mode, mut modes, mut named) = (gfx.NextDisplayInfo(INVALID), 0, 0);
    while mode != INVALID {
        modes += 1;
        ensure!(modes < 10_000 && !gfx.FindDisplayInfo(mode).is_null());
        let display = gfx.GetDisplayInfoData::<t::DisplayInfo>(mode).ok_or("no DisplayInfo")?;
        // The header names the real mode: the default monitor's mode 0 answers as PAL or NTSC.
        ensure!(display.Header.StructID == t::DTAG_DISP);
        ensure!((display.NotAvailable == 0) == (gfx.ModeNotAvailable(mode) == 0));
        if let Some(size) = gfx.GetDisplayInfoData::<t::DimensionInfo>(mode) {
            ensure!(size.Header.StructID == t::DTAG_DIMS && size.MaxDepth >= 1 && size.Nominal.MaxX > size.Nominal.MinX && size.MinRasterWidth <= size.MaxRasterWidth);
        }
        if let Some(monitor) = gfx.GetDisplayInfoData::<t::MonitorInfo>(mode) {
            ensure!(monitor.Header.StructID == t::DTAG_MNTR && monitor.TotalRows > 0);
        }
        if let Some(name) = gfx.GetDisplayInfoData::<t::NameInfo>(mode) {
            ensure!(name.Header.StructID == t::DTAG_NAME && name.Name.contains(&0));
            named += 1;
        }
        mode = gfx.NextDisplayInfo(mode);
    }
    println!("ndk: graphics modes {modes}, named {named}");
    ensure!(modes >= 1);
    // Numbers that name no mode.
    for unknown in [INVALID, 0xDEAD_BEEF, 0x7FFF_FFFF, 0x0BAD_0000] {
        ensure!(gfx.FindDisplayInfo(unknown).is_null() && gfx.GetDisplayInfoData::<t::DisplayInfo>(unknown).is_none() && gfx.GetDisplayInfoData::<t::NameInfo>(unknown).is_none());
        ensure!(gfx.ModeNotAvailable(unknown) != 0);
        let _ = gfx.NextDisplayInfo(unknown);
    }
    Ok(())
}

pub fn check() -> Check {
    let Ok(gfx) = Graphics::open(37) else {
        println!("skipped");
        return Ok(());
    };
    ensure!((0..=2047).contains(&gfx.VBeamPos()));
    gfx.WaitBlit();
    let frames = (0..3).map(|_| { gfx.WaitTOF(); gfx.VBeamPos() }).filter(|line| *line < 200).count();
    ensure!(frames == 3);

    println!("ndk: graphics drawing");
    keeps_no_memory(|| drawing(&gfx))?;
    println!("ndk: graphics BltBitMap with mask 1 reports {} planes", MASKED_PLANES.load(core::sync::atomic::Ordering::Relaxed));
    keeps_no_memory(|| bitmaps(&gfx))?;
    tabled_font(&gfx)?;
    let mut read = (0, None, None);
    keeps_no_memory(|| measuring(&gfx).map(|seen| read = seen))?;
    let default = amiga_sys::graphics::FontAttr::default_font(&gfx).ok_or("no default font")?;
    println!("ndk: graphics measured without a bitmap; ReadPixelArray8 of 10 by 4 returned {}; TextFit of 8-pixel characters inside an extent 24 wide to x = 23: {:?}, 25 wide to x = 24: {:?}; default font {:?} {}", read.0, read.1, read.2, default.ta_Name(), default.ta_YSize);
    println!("ndk: graphics V39");
    newer(&gfx)?;
    println!("ndk: graphics layered");
    keeps_no_memory(|| layered(&gfx))?;
    println!("ndk: graphics regions, fonts");
    keeps_no_memory(|| regions(&gfx))?;
    starved_region(&gfx)?;
    keeps_no_memory(|| fonts(&gfx))?;
    println!("ndk: graphics rasters, colours");
    keeps_no_memory(|| rasters_and_colours(&gfx))?;
    println!("ndk: graphics pens");
    keeps_no_memory(|| pens(&gfx))?;
    println!("ndk: graphics screen colours");
    screen_colours(&gfx)?;
    println!("ndk: graphics database");
    database(&gfx)
}
