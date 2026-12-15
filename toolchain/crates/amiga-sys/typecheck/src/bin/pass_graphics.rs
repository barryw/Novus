//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn drawing(gfx: &Graphics, window: NonNull<t::Window>) -> Option<()> {
    let font = gfx.OpenFont(c"topaz.font", 8, t::FSF_BOLD as u8, 0)?;
    let bitmap = gfx.InitBitMap(2, 320, 200)?;
    let rp = gfx.InitRastPort(&bitmap)?;
    gfx.SetAPen(&rp, 1);
    gfx.SetBPen(&rp, 0);
    gfx.SetDrMd(&rp, t::JAM2 as u8);
    gfx.SetRast(&rp, 0);
    gfx.Move(&rp, 0, 8);
    let _: bool = gfx.SetFont(&rp, &font);
    let _: (u32, u32) = (gfx.AskSoftStyle(&rp), gfx.SetSoftStyle(&rp, t::FSF_ITALIC, t::FSF_ITALIC));
    let drawn: bool = gfx.Text(&rp, b"text") && gfx.Draw(&rp, 10, 10) && gfx.RectFill(&rp, 0, 0, 9, 9);
    let _: (Option<i16>, Option<t::TextExtent>, t::TextExtent) = (gfx.TextLength(&rp, b"text"), gfx.TextExtent(&rp, b"text"), gfx.FontExtent(&font));
    let _: bool = gfx.WritePixel(&rp, 1, 1) && gfx.DrawEllipse(&rp, 50, 50, 10, 5) && gfx.PolyDraw(&rp, &[[1, 2], [3, 4]]);
    let _: Option<u32> = gfx.ReadPixel(&rp, 1, 1);
    let _: bool = gfx.ScrollRaster(&rp, 1, 1, 0, 0, 9, 9) && gfx.EraseRect(&rp, 0, 0, 9, 9);
    let _: (i16, i16) = rp.position();
    let other = gfx.InitBitMap(2, 64, 64)?;
    let _: Option<i32> = gfx.BltBitMap(&bitmap, 0, 0, &other, 0, 0, 64, 64, 0xC0, 0xFF);
    let _: Option<i32> = gfx.BltBitMap(&bitmap, 0, 0, &bitmap, 8, 8, 64, 64, 0xC0, 0xFF);
    let _: bool = gfx.BltBitMapRastPort(&other, 0, 0, &rp, 0, 0, 64, 64, 0xC0) && gfx.ClipBlit(&rp, 0, 0, &rp, 64, 64, 32, 32, 0xC0);
    // A window's RastPort is borrowed, then drawn into like any other.
    // SAFETY: compile-only.
    let borrowed = unsafe { RastPort::from_raw(gfx, NonNull::new((*window.as_ptr()).RPort)?) };
    // Its font is not the guard's to lend: the method refuses, the raw vector sets it.
    let refused: bool = gfx.SetFont(&borrowed, &font);
    // SAFETY: compile-only.
    unsafe { amiga_sys::graphics::SetFont(gfx.as_raw(), borrowed.as_raw().as_ptr(), font.as_raw().as_ptr()) };
    gfx.Text(&borrowed, b"in a window");
    let _: NonNull<t::RastPort> = borrowed.as_raw();
    // SAFETY: compile-only; the window keeps its RastPort.
    let _: NonNull<t::RastPort> = unsafe { borrowed.into_raw() };
    // SAFETY: compile-only.
    let _: (NonNull<t::BitMap>, NonNull<t::TextFont>) = (bitmap.as_raw(), font.as_raw());
    drop(rp);
    gfx.CloseFont(font);
    // SAFETY: compile-only.
    let _: NonNull<t::BitMap> = unsafe { other.into_raw() };
    Some(())
}

fn regions(gfx: &Graphics) -> Option<bool> {
    let mut region = gfx.NewRegion()?;
    let mut other = gfx.NewRegion()?;
    let rectangle = t::Rectangle { MinX: 0, MinY: 0, MaxX: 9, MaxY: 9 };
    let ok = gfx.OrRectRegion(&mut region, &rectangle) && gfx.XorRectRegion(&mut region, &rectangle) && gfx.ClearRectRegion(&mut region, &rectangle);
    let ok: bool = ok && gfx.AndRectRegion(&mut region, &rectangle);
    let ok = ok && gfx.OrRegionRegion(&region, &mut other) && gfx.AndRegionRegion(&region, &mut other) && gfx.XorRegionRegion(&region, &mut other);
    let ok: bool = ok && gfx.ClearRegion(&mut region);
    let _: (t::Rectangle, bool, bool, NonNull<t::Region>) = (region.bounds(), region.is_empty(), region.is_poisoned(), region.as_raw());
    gfx.DisposeRegion(region);
    // SAFETY: compile-only.
    let again = unsafe { Region::from_raw(gfx, other.into_raw()) };
    Some(ok)
}

fn memory_and_colours(gfx: &Graphics) -> Option<()> {
    let raster = gfx.AllocRaster(320, 200)?;
    let _: (*mut u8, usize, bool) = (raster.as_ptr(), raster.len(), raster.is_empty());
    gfx.FreeRaster(raster);
    let cm = gfx.GetColorMap(32)?;
    let _: bool = gfx.SetRGB4CM(&cm, 1, 15, 0, 0);
    let _: Option<u16> = gfx.GetRGB4(&cm, 1);
    let _: (usize, bool, NonNull<t::ColorMap>) = (cm.len(), cm.is_empty(), cm.as_raw());
    if let Some(v39) = gfx.v39() {
        let _: bool = v39.SetRGB32CM(&cm, 1, !0, 0, 0);
        let mut table = [[0u32; 3]; 4];
        let _: bool = v39.GetRGB32(&cm, 0, &mut table);
        let _: i32 = v39.FindColor(&cm, !0, 0, 0, -1);
        let pen = v39.ObtainBestPenA(&cm, !0, 0, 0, Precision::Gui, false)?;
        let exclusive = v39.ObtainPen(&cm, None, 0, 0, 0, t::PEN_EXCLUSIVE | t::PEN_NO_SETCOLOR)?;
        let _: Option<amiga_sys::graphics::Pen> = v39.ObtainPen(&cm, Some(3), 0, 0, 0, 0);
        let _: u32 = pen.number();
        v39.ReleasePen(pen);
        // SAFETY: compile-only.
        let _: u32 = unsafe { exclusive.into_raw() };
    }
    gfx.FreeColorMap(cm);
    Some(())
}

fn modes(gfx: &Graphics) {
    let first: u32 = gfx.NextDisplayInfo(t::INVALID_ID as u32);
    let _: t::DisplayInfoHandle = gfx.FindDisplayInfo(first);
    let _: i32 = gfx.ModeNotAvailable(first);
    let _: Option<t::DisplayInfo> = gfx.GetDisplayInfoData(first);
    let _: Option<t::DimensionInfo> = gfx.GetDisplayInfoData(first);
    let _: Option<t::MonitorInfo> = gfx.GetDisplayInfoData(first);
    let name = gfx.GetDisplayInfoData::<t::NameInfo>(first);
    let _: i32 = gfx.VBeamPos();
    gfx.WaitTOF();
    gfx.WaitBlit();
}

fn screen_mode(gfx: &Graphics, intuition: &Intuition) {
    if let Some(screen) = intuition.LockPubScreen(c"Workbench") {
        let _: u32 = gfx.GetVPModeID(&screen);
    }
}

/// Text is measured on a RastPort that has no bitmap; it borrows its font.
fn measuring<'a>(gfx: &'a Graphics, font: &'a TextFont<'a>, source: &RastPort<'_>) -> Option<RastPort<'a>> {
    let ruler: RastPort<'a> = gfx.InitRastPort(None)?;
    let _: bool = gfx.SetFont(&ruler, font) && ruler.is_read_only();
    let _: (Option<i16>, Option<t::TextExtent>) = (gfx.TextLength(&ruler, b"text"), gfx.TextExtent(&ruler, b"text"));
    let fitted: Option<(u32, t::TextExtent)> = gfx.TextFit(&ruler, b"text", None, 1, 60, 8);
    let _: Option<(u32, t::TextExtent)> = gfx.TextFit(&ruler, b"text", Some(&gfx.FontExtent(font)), -1, 60, 8);
    // Pens as an array, through a scratch RastPort of the program's own.
    let scratch = gfx.InitBitMap(2, 16, 1)?;
    let temprp = gfx.InitRastPort(&scratch)?;
    let mut pens = [0u8; 16 * 4];
    let _: Option<i32> = gfx.ReadPixelArray8(source, 0, 0, 9, 3, &mut pens, &temprp);
    // The default font by name and size, with no buffer to size.
    let attr: amiga_sys::graphics::FontAttr = amiga_sys::graphics::FontAttr::default_font(gfx)?;
    let _: (&core::ffi::CStr, u16, u8, u8, usize) = (attr.ta_Name(), attr.ta_YSize, attr.ta_Style, attr.ta_Flags, amiga_sys::graphics::MAXFONTNAME);
    let _: Option<TextFont<'_>> = gfx.OpenFont(attr.ta_Name(), attr.ta_YSize, attr.ta_Style, attr.ta_Flags);
    Some(ruler)
}

/// A bitmap from a level handle that is gone borrows the library alone.
fn through_level(gfx: &Graphics) -> Option<(BitMap<'_>, BitMap<'_>)> {
    let bitmap = gfx.v39()?.AllocBitMap(320, 200, 4, t::BMF_CLEAR, None)?;
    let _: (u32, u32, u8, bool) = (bitmap.width(), bitmap.height(), bitmap.depth(), bitmap.is_read_only());
    Some((bitmap, gfx.v40()?.AllocBitMap(16, 16, 1, 0, None)?))
}

fn newer(gfx: &Graphics) -> Option<()> {
    let v39 = gfx.v39()?;
    let bitmap = v39.AllocBitMap(320, 200, 4, t::BMF_CLEAR, None)?;
    let friend = v39.AllocBitMap(64, 64, 4, t::BMF_CLEAR | t::BMF_INTERLEAVED, Some(&bitmap))?;
    let _: u32 = v39.GetBitMapAttr(&bitmap, t::BMA_WIDTH);
    // A level also has every older vector, and older methods take newer guards.
    let rp = v39.InitRastPort(&bitmap)?;
    let _: (u32, u32, u32, u32) = (v39.GetAPen(&rp), v39.GetBPen(&rp), v39.GetDrMd(&rp), v39.GetOutlinePen(&rp));
    let _: u32 = v39.SetOutlinePen(&rp, 1);
    let _: bool = v39.SetWriteMask(&rp, 0xFF);
    v39.SetMaxPen(&rp, 15);
    v39.SetABPenDrMd(&rp, 1, 0, t::JAM1);
    let _: bool = v39.ScrollRasterBF(&rp, 1, 1, 0, 0, 9, 9) && gfx.BltBitMapRastPort(&friend, 0, 0, &rp, 0, 0, 64, 64, 0xC0);
    let tags = Tags::new().tag(t::BIDTAG_NominalWidth, 640u32).tag(t::BIDTAG_NominalHeight, 400u32).tag(t::BIDTAG_Depth, 4u32);
    let _: u32 = v39.BestModeIDA(&tags);
    if let Some(v40) = gfx.v40() {
        let _: bool = v40.WriteChunkyPixels(&rp, 0, 0, 1, 1, &[1, 2, 3, 4], 2);
    }
    drop(rp);
    v39.FreeBitMap(friend);
    // SAFETY: compile-only.
    let again = unsafe { BitMap::from_raw(gfx, bitmap.into_raw()) };
    Some(())
}

fn main() {
    let _ = (drawing as fn(_, _) -> _, regions as fn(_) -> _, memory_and_colours as fn(_) -> _, modes as fn(_), newer as fn(_) -> _, measuring as fn(_, _, _) -> _, through_level as fn(_) -> _);
}
