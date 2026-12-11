//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, ClipboardHandle, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

const ILBM: u32 = u32::from_be_bytes(*b"ILBM");
const BMHD: u32 = u32::from_be_bytes(*b"BMHD");
const BODY: u32 = u32::from_be_bytes(*b"BODY");
const CRNG: u32 = u32::from_be_bytes(*b"CRNG");

fn read(dos: &Dos, iffparse: &Iffparse) -> Result<usize, Box<dyn core::error::Error>> {
    let file = dos.Open(c"picture.iff", OpenMode::Old)?;
    let mut iff = iffparse.AllocIFF().ok_or("no memory")?;
    iffparse.InitIFFasDOS(&mut iff, &file)?;
    iffparse.OpenIFF(&mut iff, Mode::Read)?;
    iffparse.PropChunk(&mut iff, ILBM, BMHD)?;
    iffparse.PropChunks(&mut iff, &[[ILBM, BMHD]])?;
    iffparse.CollectionChunk(&mut iff, ILBM, CRNG)?;
    iffparse.CollectionChunks(&mut iff, &[[ILBM, CRNG]])?;
    iffparse.StopChunk(&mut iff, ILBM, BODY)?;
    iffparse.StopChunks(&mut iff, &[[ILBM, BODY], [ILBM, CRNG]])?;
    iffparse.StopOnExit(&mut iff, ILBM, u32::from_be_bytes(*b"FORM"))?;
    for control in [Control::Scan, Control::Step, Control::RawStep] {
        let step: Result<(), Error> = iffparse.ParseIFF(&mut iff, control);
        if step == Err(Error::EOF) || step == Err(Error::EOC) {
            break;
        }
    }
    let header: Option<&[u8]> = iffparse.FindProp(&iff, ILBM, BMHD);
    let ranges: usize = iffparse.FindCollection(&iff, ILBM, CRNG).map(<[u8]>::len).sum();
    let chunk: Option<Chunk> = iffparse.CurrentChunk(&iff);
    let mut body = [0u8; 64];
    // Stored chunks stay usable while the current one is read.
    let read: usize = iffparse.ReadChunkBytes(&iff, &mut body)? + header.map_or(0, <[u8]>::len) + ranges;
    let mode: Option<Mode> = iff.mode();
    iffparse.CloseIFF(&mut iff);
    // The handle can be opened again, and is closed and freed when dropped.
    iffparse.OpenIFF(&mut iff, Mode::Read)?;
    Ok(read)
}

fn write(dos: &Dos, iffparse: &Iffparse) -> Result<(), Box<dyn core::error::Error>> {
    let file = dos.Open(c"RAM:picture.iff", OpenMode::New)?;
    let mut iff = iffparse.AllocIFF().ok_or("no memory")?;
    iffparse.InitIFFasDOS(&mut iff, &file)?;
    iffparse.OpenIFF(&mut iff, Mode::Write)?;
    iffparse.PushChunk(&mut iff, ILBM, u32::from_be_bytes(*b"FORM"), None)?;
    iffparse.PushChunk(&mut iff, 0, BODY, Some(4))?;
    let written: usize = iffparse.WriteChunkBytes(&iff, b"body")?;
    iffparse.PopChunk(&mut iff)?;
    iffparse.PopChunk(&mut iff)?;
    iffparse.CloseIFF(&mut iff);
    iffparse.FreeIFF(iff);
    // With the handle gone the file can be closed and its error seen.
    dos.Close(file)?;
    Ok(())
}

/// One handle writes a clip and reads it back; it owns the clipboard.
fn clip(iffparse: &Iffparse) -> Result<usize, Box<dyn core::error::Error>> {
    const FTXT: u32 = u32::from_be_bytes(*b"FTXT");
    const CHRS: u32 = u32::from_be_bytes(*b"CHRS");
    let clipboard: ClipboardHandle<'_> = iffparse.OpenClipboard(t::PRIMARY_CLIP as u8).ok_or("no clipboard")?;
    let raw: NonNull<t::ClipboardHandle> = clipboard.as_raw();
    let mut iff = iffparse.AllocIFF().ok_or("no memory")?;
    iffparse.InitIFFasClip(&mut iff, clipboard)?;
    let owned: Option<&ClipboardHandle<'_>> = iff.clipboard();
    iffparse.OpenIFF(&mut iff, Mode::Write)?;
    iffparse.PushChunk(&mut iff, FTXT, u32::from_be_bytes(*b"FORM"), None)?;
    iffparse.PushChunk(&mut iff, 0, CHRS, None)?;
    iffparse.WriteChunkBytes(&iff, b"text")?;
    iffparse.PopChunk(&mut iff)?;
    iffparse.PopChunk(&mut iff)?;
    iffparse.CloseIFF(&mut iff);
    iffparse.OpenIFF(&mut iff, Mode::Read)?;
    iffparse.StopChunk(&mut iff, FTXT, CHRS)?;
    iffparse.ParseIFF(&mut iff, Control::Scan)?;
    let mut text = [0u8; 16];
    let read = iffparse.ReadChunkBytes(&iff, &mut text)?;
    // Another clipboard replaces the first, which is closed; a file would too.
    let second = iffparse.OpenClipboard(1).ok_or("no clipboard")?;
    iffparse.CloseIFF(&mut iff);
    iffparse.InitIFFasClip(&mut iff, second)?;
    // A clipboard that is not wanted is closed, by name or by dropping it.
    let third = iffparse.OpenClipboard(2).ok_or("no clipboard")?;
    iffparse.CloseClipboard(third);
    // SAFETY: compile-only.
    let kept: NonNull<t::ClipboardHandle> = unsafe { iffparse.OpenClipboard(3).ok_or("no clipboard")?.into_raw() };
    // SAFETY: compile-only.
    drop(unsafe { ClipboardHandle::from_raw(iffparse, kept) });
    Ok(read)
}

fn other(iffparse: &Iffparse) {
    let mut text = [0u8; 5];
    let name: &core::ffi::CStr = iffparse.IDtoStr(ILBM, &mut text);
    // Marked safe in the review table.
    let good: bool = iffparse.GoodID(BODY as i32) != 0 && iffparse.GoodType(ILBM as i32) != 0;
    if let Some(iff) = iffparse.AllocIFF() {
        let raw: NonNull<t::IFFHandle> = iff.as_raw();
        // SAFETY: compile-only.
        let raw: NonNull<t::IFFHandle> = unsafe { iff.into_raw() };
        // SAFETY: compile-only.
        let Some(again) = (unsafe { amiga_sys::iffparse::Handle::from_raw(iffparse, raw) }) else { return };
        // SAFETY: compile-only.
        let _: Option<NonNull<t::ContextNode>> = unsafe { iffparse.FindPropContext(again.as_raw()) };
    }
}

fn main() {
    let _ = (read as fn(_, _) -> _, write as fn(_, _) -> _, clip as fn(_) -> _, other as fn(_));
}
