//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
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

fn other(iffparse: &Iffparse) {
    let mut text = [0u8; 5];
    let name: &core::ffi::CStr = iffparse.IDtoStr(ILBM, &mut text);
    // Marked safe in the review table.
    let good: bool = iffparse.GoodID(BODY as i32) != 0 && iffparse.GoodType(ILBM as i32) != 0;
    if let Some(iff) = iffparse.AllocIFF() {
        let raw: NonNull<t::IFFHandle> = iff.as_raw();
        let raw: NonNull<t::IFFHandle> = iff.into_raw();
        // SAFETY: compile-only.
        let again = unsafe { amiga_sys::iffparse::Handle::from_raw(iffparse, raw) };
        // SAFETY: compile-only.
        let _: Option<NonNull<t::ContextNode>> = unsafe { iffparse.FindPropContext(again.as_raw()) };
    }
}

fn main() {
    let _ = (read as fn(_, _) -> _, write as fn(_, _) -> _, other as fn(_));
}
