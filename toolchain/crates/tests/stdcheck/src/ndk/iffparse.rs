//! `iffparse.library`: the reviewed methods of `amiga_sys::Iffparse`.

use crate::Check;
use amiga_sys::dos::{OpenMode, SeekFrom};
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::types as t;
use amiga_sys::{Dos, Iffparse};

const fn id(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}

const FORM: u32 = id(b"FORM");
const TEST: u32 = id(b"TEST");
const NAME: u32 = id(b"NAME");
const MARK: u32 = id(b"MARK");
const DATA: u32 = id(b"DATA");

pub fn check() -> Check {
    let Ok(iffparse) = Iffparse::open(37) else {
        println!("skipped");
        return Ok(());
    };
    let dos = Dos::open(37).map_err(|error| error.to_string())?;
    let dos_error = |error: amiga_sys::dos::Error| error.to_string();
    let iff_error = |error: Error| error.to_string();
    let path = c"RAM:novus-iffparse-check";

    // The vectors that only compute.
    ensure!(iffparse.GoodID(DATA as i32) != 0 && iffparse.GoodID(0) == 0);
    ensure!(iffparse.GoodType(id(b"ILBM") as i32) != 0 && iffparse.GoodType(0) == 0);
    for number in [1, -1, i32::MIN, i32::MAX, 0x2020_2020] {
        let _ = (iffparse.GoodID(number), iffparse.GoodType(number));
    }
    let mut text = [0xffu8; 5];
    ensure!(iffparse.IDtoStr(id(b"ILBM"), &mut text) == c"ILBM");
    ensure!(text == *b"ILBM\0");
    ensure!(iffparse.IDtoStr(0, &mut text) == c"");
    ensure!(Error::EOF.to_string() == "IFF error -1" && Error::STATE != Error::NOT_A_PROCESS);

    // Writing. Each call is refused in the states the Autodocs do not allow.
    {
        let file = dos.Open(path, OpenMode::New).map_err(dos_error)?;
        let mut iff = iffparse.AllocIFF().ok_or("AllocIFF failed")?;
        ensure!(iff.mode().is_none());
        ensure!(iffparse.OpenIFF(&mut iff, Mode::Write) == Err(Error::NOHOOK));
        ensure!(iffparse.ParseIFF(&mut iff, Control::Scan) == Err(Error::STATE));
        ensure!(iffparse.WriteChunkBytes(&iff, b"x") == Err(Error::STATE));
        ensure!(iffparse.ReadChunkBytes(&iff, &mut text) == Err(Error::STATE));
        ensure!(iffparse.PushChunk(&mut iff, TEST, FORM, None) == Err(Error::STATE));
        ensure!(iffparse.PopChunk(&mut iff) == Err(Error::STATE));
        ensure!(iffparse.CurrentChunk(&iff).is_none());
        ensure!(iffparse.FindProp(&iff, TEST, NAME).is_none());
        ensure!(iffparse.FindCollection(&iff, TEST, MARK).next().is_none());
        iffparse.CloseIFF(&mut iff);

        iffparse.InitIFFasDOS(&mut iff, &file).map_err(iff_error)?;
        iffparse.OpenIFF(&mut iff, Mode::Write).map_err(iff_error)?;
        ensure!(iff.mode() == Some(Mode::Write));
        ensure!(iffparse.OpenIFF(&mut iff, Mode::Write) == Err(Error::STATE));
        ensure!(iffparse.InitIFFasDOS(&mut iff, &file) == Err(Error::STATE));
        // Open, but in no chunk yet.
        ensure!(iffparse.CurrentChunk(&iff).is_none());
        ensure!(iffparse.WriteChunkBytes(&iff, b"x") == Err(Error::STATE));
        ensure!(iffparse.PopChunk(&mut iff) == Err(Error::STATE));
        ensure!(iffparse.ReadChunkBytes(&iff, &mut text) == Err(Error::STATE));
        ensure!(iffparse.ParseIFF(&mut iff, Control::Scan) == Err(Error::STATE));

        iffparse.PushChunk(&mut iff, TEST, FORM, None).map_err(iff_error)?;
        let form = iffparse.CurrentChunk(&iff).ok_or("no current chunk")?;
        ensure!(form.id == FORM && form.type_ == TEST);
        // A chunk pushed with a size takes no more than that.
        iffparse.PushChunk(&mut iff, 0, NAME, Some(5)).map_err(iff_error)?;
        ensure!(iffparse.WriteChunkBytes(&iff, b"novus!") == Ok(5));
        ensure!(iffparse.WriteChunkBytes(&iff, b"") == Ok(0));
        iffparse.PopChunk(&mut iff).map_err(iff_error)?;
        for mark in [&b"one"[..], b"second"] {
            iffparse.PushChunk(&mut iff, 0, MARK, None).map_err(iff_error)?;
            ensure!(iffparse.WriteChunkBytes(&iff, mark) == Ok(mark.len()));
            iffparse.PopChunk(&mut iff).map_err(iff_error)?;
        }
        iffparse.PushChunk(&mut iff, 0, DATA, None).map_err(iff_error)?;
        ensure!(iffparse.WriteChunkBytes(&iff, b"0123456789") == Ok(10));
        let data = iffparse.CurrentChunk(&iff).ok_or("no current chunk")?;
        ensure!(data.id == DATA && data.type_ == TEST && data.scan == 10);
        iffparse.PopChunk(&mut iff).map_err(iff_error)?;
        iffparse.PopChunk(&mut iff).map_err(iff_error)?;
        ensure!(iffparse.PopChunk(&mut iff) == Err(Error::STATE));
        iffparse.CloseIFF(&mut iff);
        ensure!(iff.mode().is_none());
        iffparse.CloseIFF(&mut iff);
        iffparse.FreeIFF(iff);
        ensure!(dos.Close(file) == Ok(()));
    }

    // Reading it back.
    {
        let file = dos.Open(path, OpenMode::Old).map_err(dos_error)?;
        let mut iff = iffparse.AllocIFF().ok_or("AllocIFF failed")?;
        // Declared before the handle is open: kept until it is freed.
        iffparse.PropChunk(&mut iff, TEST, NAME).map_err(iff_error)?;
        iffparse.CollectionChunks(&mut iff, &[[TEST, MARK]]).map_err(iff_error)?;
        iffparse.StopChunks(&mut iff, &[]).map_err(iff_error)?;
        iffparse.InitIFFasDOS(&mut iff, &file).map_err(iff_error)?;
        for pass in 0..2 {
            iffparse.OpenIFF(&mut iff, Mode::Read).map_err(iff_error)?;
            ensure!(iff.mode() == Some(Mode::Read));
            iffparse.StopChunk(&mut iff, TEST, DATA).map_err(iff_error)?;
            iffparse.StopOnExit(&mut iff, TEST, FORM).map_err(iff_error)?;
            ensure!(iffparse.PushChunk(&mut iff, TEST, FORM, None) == Err(Error::STATE));
            ensure!(iffparse.WriteChunkBytes(&iff, b"x") == Err(Error::STATE));
            ensure!(iffparse.PopChunk(&mut iff) == Err(Error::STATE));
            let mut buffer = [0u8; 16];
            ensure!(iffparse.ReadChunkBytes(&iff, &mut buffer) == Err(Error::STATE));

            ensure!(iffparse.ParseIFF(&mut iff, Control::Scan) == Ok(()));
            ensure!(iffparse.CurrentChunk(&iff) == Some(Chunk { id: DATA, type_: TEST, size: 10, scan: 0 }));
            let name = iffparse.FindProp(&iff, TEST, NAME).ok_or("no NAME property")?;
            ensure!(name == b"novus");
            ensure!(iffparse.FindProp(&iff, TEST, DATA).is_none());
            let marks: Vec<&[u8]> = iffparse.FindCollection(&iff, TEST, MARK).collect();
            ensure!(marks == [&b"second"[..], b"one"]);
            ensure!(iffparse.FindCollection(&iff, TEST, NAME).next().is_none());
            ensure!(iffparse.ReadChunkBytes(&iff, &mut buffer[..4]) == Ok(4) && &buffer[..4] == b"0123");
            ensure!(iffparse.ReadChunkBytes(&iff, &mut buffer[..0]) == Ok(0));
            ensure!(iffparse.ReadChunkBytes(&iff, &mut buffer) == Ok(6) && &buffer[..6] == b"456789");
            ensure!(iffparse.ReadChunkBytes(&iff, &mut buffer) == Ok(0));
            // What was stored outlives reading the current chunk.
            ensure!(name == b"novus" && marks[1] == b"one");

            ensure!(iffparse.ParseIFF(&mut iff, Control::Scan) == Err(Error::EOC));
            ensure!(iffparse.CurrentChunk(&iff).map(|chunk| chunk.id) == Some(FORM));
            ensure!(iffparse.ParseIFF(&mut iff, Control::Scan) == Err(Error::EOF));
            // The end is remembered: the library is not asked again.
            ensure!(iffparse.ParseIFF(&mut iff, Control::Step) == Err(Error::EOF));
            let _ = iffparse.FindProp(&iff, TEST, NAME);
            let _ = iffparse.ReadChunkBytes(&iff, &mut buffer);
            if pass == 0 {
                iffparse.CloseIFF(&mut iff);
                ensure!(dos.Seek(&file, 0, SeekFrom::Beginning).is_ok());
            }
        }
        // Still open here: dropping the handle closes and frees it.
    }

    // Stepping through the same file, chunk by chunk.
    {
        let file = dos.Open(path, OpenMode::Old).map_err(dos_error)?;
        let mut iff = iffparse.AllocIFF().ok_or("AllocIFF failed")?;
        iffparse.InitIFFasDOS(&mut iff, &file).map_err(iff_error)?;
        iffparse.OpenIFF(&mut iff, Mode::Read).map_err(iff_error)?;
        let mut entered = Vec::new();
        let mut left = 0;
        let end = loop {
            match iffparse.ParseIFF(&mut iff, Control::RawStep) {
                Ok(()) => entered.push(iffparse.CurrentChunk(&iff).ok_or("entered no chunk")?.id),
                Err(Error::EOC) => left += 1,
                Err(error) => break error,
            }
            ensure!(entered.len() + left < 64);
        };
        ensure!(end == Error::EOF);
        ensure!(entered == [FORM, NAME, MARK, MARK, DATA] && left == 5);
    }

    // A file that is not IFF, and an empty one.
    for contents in [&b"this is not an IFF file at all"[..], b""] {
        let file = dos.Open(path, OpenMode::New).map_err(dos_error)?;
        ensure!(dos.Write(&file, contents) == Ok(contents.len()));
        ensure!(dos.Seek(&file, 0, SeekFrom::Beginning).is_ok());
        let mut iff = iffparse.AllocIFF().ok_or("AllocIFF failed")?;
        iffparse.InitIFFasDOS(&mut iff, &file).map_err(iff_error)?;
        iffparse.OpenIFF(&mut iff, Mode::Read).map_err(iff_error)?;
        let error = iffparse.ParseIFF(&mut iff, Control::Scan).err().ok_or("parsed a file that is not IFF")?;
        ensure!(error != Error::STATE && error != Error::EOC);
        ensure!(iffparse.ParseIFF(&mut iff, Control::Scan) == Err(error));
    }

    // Every handle let go of its file, and freed its memory.
    ensure!(dos.DeleteFile(path) == Ok(()));
    // SAFETY: AvailMem only reads the free lists.
    let free = || unsafe { amiga_sys::exec::AvailMem(amiga_sys::exec_base(), t::MEMF_ANY) };
    let before = free();
    for _ in 0..2000 {
        let mut iff = iffparse.AllocIFF().ok_or("AllocIFF failed")?;
        iffparse.PropChunks(&mut iff, &[[TEST, NAME], [TEST, DATA]]).map_err(iff_error)?;
        iffparse.StopOnExit(&mut iff, TEST, FORM).map_err(iff_error)?;
        iffparse.CollectionChunk(&mut iff, TEST, MARK).map_err(iff_error)?;
    }
    ensure!(free() + 16 * 1024 > before);
    Ok(())
}
