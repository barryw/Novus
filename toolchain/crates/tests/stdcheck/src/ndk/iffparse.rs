//! `iffparse.library`: the reviewed methods of `amiga_sys::Iffparse`.

use crate::Check;
use amiga_sys::dos::{OpenMode, SeekFrom};
use amiga_sys::iffparse::{Chunk, ClipboardHandle, Control, Error, Mode};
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
    // Handles forgotten are freed when the handle of the library they came from is dropped.
    let second = Iffparse::open(37).map_err(|error| error.to_string())?;
    super::exit::forgotten("iffparse handles", second, 100, |iffparse| iffparse.AllocIFF().map(std::mem::forget).is_some())?;
    clipboard(&iffparse, &dos)
}

const FTXT: u32 = id(b"FTXT");
const CHRS: u32 = id(b"CHRS");
const ILBM: u32 = id(b"ILBM");
const BMHD: u32 = id(b"BMHD");
const CMAP: u32 = id(b"CMAP");
const BODY: u32 = id(b"BODY");

/// A clipboard unit no program is likely to use, so that the user's clip in
/// `PRIMARY_CLIP` stays as it is, and one that is never written.
const UNIT: u8 = 177;
const EMPTY_UNIT: u8 = 178;

/// A 16 by 2 picture of one bitplane: its header, two colours and two rows.
const HEADER: [u8; 20] = [0, 16, 0, 2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 10, 11, 1, 64, 0, 200];
const COLOURS: [u8; 6] = [0, 0, 0, 255, 255, 255];
const ROWS: [u8; 4] = [0xAA, 0x55, 0x0F, 0xF0];

/// Writes `chunks` as one `FORM` of `type_` to the handle's stream.
fn write_form(iffparse: &Iffparse, iff: &mut amiga_sys::iffparse::Handle<'_>, type_: u32, chunks: &[(u32, &[u8])]) -> Result<(), Error> {
    iffparse.OpenIFF(iff, Mode::Write)?;
    iffparse.PushChunk(iff, type_, FORM, None)?;
    for (chunk, bytes) in chunks {
        iffparse.PushChunk(iff, 0, *chunk, None)?;
        if iffparse.WriteChunkBytes(iff, bytes)? != bytes.len() {
            return Err(Error::WRITE);
        }
        iffparse.PopChunk(iff)?;
    }
    iffparse.PopChunk(iff)
}

/// Reads the text of the `FORM FTXT` on the handle's stream.
fn read_text(iffparse: &Iffparse, iff: &mut amiga_sys::iffparse::Handle<'_>) -> Result<Vec<u8>, Error> {
    iffparse.OpenIFF(iff, Mode::Read)?;
    iffparse.StopChunk(iff, FTXT, CHRS)?;
    iffparse.ParseIFF(iff, Control::Scan)?;
    let mut text = vec![0u8; 64];
    let read = iffparse.ReadChunkBytes(iff, &mut text)?;
    text.truncate(read);
    Ok(text)
}

/// The clipboard as an IFF stream: text and a picture written and read back
/// through `OpenClipboard` and `InitIFFasClip`.
fn clipboard(iffparse: &Iffparse, dos: &Dos) -> Check {
    let iff_error = |error: Error| error.to_string();
    let Some(clip) = iffparse.OpenClipboard(UNIT) else {
        // Refused before V39, whose OpenClipboard is not safe to call.
        println!("ndk: iffparse clipboard skipped (iffparse.library {}, {})", iffparse.version(), if iffparse.version() < 39 { "refused before V39" } else { "no clipboard.device" });
        return Ok(());
    };
    println!("ndk: iffparse clipboard runs (iffparse.library {})", iffparse.version());
    // SAFETY: AvailMem only reads the free lists.
    let free = || unsafe { amiga_sys::exec::AvailMem(amiga_sys::exec_base(), t::MEMF_ANY) };
    let text = &b"Novus copies this text to the clipboard."[..];

    // A guard taken apart and put together is closed once.
    // SAFETY: the guard below takes the handle over at once.
    let raw = unsafe { clip.into_raw() };
    // SAFETY: into_raw gave up the handle, which this guard now owns.
    let clip = unsafe { ClipboardHandle::from_raw(iffparse, raw) }.ok_or("no memory to list the clipboard")?;
    ensure!(clip.as_raw() == raw);
    iffparse.CloseClipboard(clip);

    let mut before = 0;
    for round in 0..40 {
        // The first rounds load the device and size the unit's clip.
        if round == 4 {
            before = free();
        }
        let clip = iffparse.OpenClipboard(UNIT).ok_or("OpenClipboard failed")?;
        let mut iff = iffparse.AllocIFF().ok_or("AllocIFF failed")?;
        ensure!(iff.clipboard().is_none());
        ensure!(iffparse.OpenIFF(&mut iff, Mode::Write) == Err(Error::NOHOOK));
        iffparse.InitIFFasClip(&mut iff, clip).map_err(iff_error)?;
        // SAFETY: the handle is allocated; one field of it is read.
        let stream = unsafe { iff.as_raw().as_ref().iff_Stream };
        ensure!(iff.clipboard().map(|clip| clip.as_raw().as_ptr() as u32) == Some(stream));

        // Text: FORM FTXT with a CHRS chunk, then read back by the same handle.
        write_form(iffparse, &mut iff, FTXT, &[(CHRS, text)]).map_err(iff_error)?;
        // An open handle takes no other stream; the clipboard offered is closed.
        let other = iffparse.OpenClipboard(EMPTY_UNIT).ok_or("OpenClipboard failed")?;
        ensure!(iffparse.InitIFFasClip(&mut iff, other) == Err(Error::STATE));
        ensure!(iff.mode() == Some(Mode::Write));
        iffparse.CloseIFF(&mut iff);
        ensure!(read_text(iffparse, &mut iff).map_err(iff_error)? == text);
        ensure!(iffparse.CurrentChunk(&iff) == Some(Chunk { id: CHRS, type_: FTXT, size: text.len() as i32, scan: text.len() as i32 }));
        ensure!(iffparse.WriteChunkBytes(&iff, b"x") == Err(Error::STATE));
        iffparse.CloseIFF(&mut iff);

        // A second handle on the same unit reads what the first posted.
        {
            let clip = iffparse.OpenClipboard(UNIT).ok_or("OpenClipboard failed")?;
            let mut second = iffparse.AllocIFF().ok_or("AllocIFF failed")?;
            iffparse.InitIFFasClip(&mut second, clip).map_err(iff_error)?;
            ensure!(read_text(iffparse, &mut second).map_err(iff_error)? == text);
            // Dropped while open for reading: CloseIFF, CloseClipboard, FreeIFF.
        }

        // A picture: FORM ILBM, left open for writing; the drop posts it.
        write_form(iffparse, &mut iff, ILBM, &[(BMHD, &HEADER), (CMAP, &COLOURS), (BODY, &ROWS)]).map_err(iff_error)?;
        drop(iff);

        let clip = iffparse.OpenClipboard(UNIT).ok_or("OpenClipboard failed")?;
        let mut iff = iffparse.AllocIFF().ok_or("AllocIFF failed")?;
        iffparse.PropChunks(&mut iff, &[[ILBM, BMHD], [ILBM, CMAP]]).map_err(iff_error)?;
        iffparse.StopChunk(&mut iff, ILBM, BODY).map_err(iff_error)?;
        iffparse.InitIFFasClip(&mut iff, clip).map_err(iff_error)?;
        iffparse.OpenIFF(&mut iff, Mode::Read).map_err(iff_error)?;
        ensure!(iffparse.ParseIFF(&mut iff, Control::Scan) == Ok(()));
        ensure!(iffparse.FindProp(&iff, ILBM, BMHD) == Some(&HEADER[..]));
        ensure!(iffparse.FindProp(&iff, ILBM, CMAP) == Some(&COLOURS[..]));
        let mut rows = [0u8; 8];
        ensure!(iffparse.ReadChunkBytes(&iff, &mut rows) == Ok(4) && rows[..4] == ROWS);
        ensure!(iffparse.ParseIFF(&mut iff, Control::Scan) == Err(Error::EOF));
        iffparse.CloseIFF(&mut iff);

        // The handle takes another clipboard, closing the one it had: a unit
        // nothing was written to holds no IFF.
        let empty = iffparse.OpenClipboard(EMPTY_UNIT).ok_or("OpenClipboard failed")?;
        iffparse.InitIFFasClip(&mut iff, empty).map_err(iff_error)?;
        let unread = iffparse.OpenIFF(&mut iff, Mode::Read).and_then(|()| iffparse.ParseIFF(&mut iff, Control::Scan));
        ensure!(unread.is_err() && unread != Err(Error::STATE) && unread != Err(Error::NOHOOK));
        iffparse.CloseIFF(&mut iff);

        // Then a file, which closes the clipboard; the text goes through it.
        {
            let path = c"RAM:novus-iffparse-clip";
            let file = dos.Open(path, OpenMode::New).map_err(|error| error.to_string())?;
            let mut iff = iffparse.AllocIFF().ok_or("AllocIFF failed")?;
            let clip = iffparse.OpenClipboard(UNIT).ok_or("OpenClipboard failed")?;
            iffparse.InitIFFasClip(&mut iff, clip).map_err(iff_error)?;
            iffparse.InitIFFasDOS(&mut iff, &file).map_err(iff_error)?;
            ensure!(iff.clipboard().is_none());
            write_form(iffparse, &mut iff, FTXT, &[(CHRS, text)]).map_err(iff_error)?;
            iffparse.CloseIFF(&mut iff);
            ensure!(dos.Seek(&file, 0, SeekFrom::Beginning).is_ok());
            ensure!(read_text(iffparse, &mut iff).map_err(iff_error)? == text);
            drop(iff);
            ensure!(dos.Close(file) == Ok(()));
            ensure!(dos.DeleteFile(path) == Ok(()));
        }

        // A handle given up with its clipboard is taken down by hand, in the
        // order its drop uses.
        let clip = iffparse.OpenClipboard(UNIT).ok_or("OpenClipboard failed")?;
        let mut iff = iffparse.AllocIFF().ok_or("AllocIFF failed")?;
        iffparse.InitIFFasClip(&mut iff, clip).map_err(iff_error)?;
        write_form(iffparse, &mut iff, FTXT, &[(CHRS, text)]).map_err(iff_error)?;
        let clip = iff.clipboard().ok_or("no clipboard")?.as_raw();
        // SAFETY: the raw calls below close and free both.
        let raw = unsafe { iff.into_raw() };
        // SAFETY: into_raw gave up the open handle and the clipboard it uses.
        unsafe {
            amiga_sys::iffparse::CloseIFF(iffparse.as_raw(), raw.as_ptr());
            amiga_sys::iffparse::CloseClipboard(iffparse.as_raw(), clip.as_ptr());
            amiga_sys::iffparse::FreeIFF(iffparse.as_raw(), raw.as_ptr());
        }
    }
    // Nothing is left behind but the clip itself, of the same size each round.
    ensure!(before.abs_diff(free()) < 4 * 1024);

    // Clipboards forgotten, alone or in an IFF handle, are closed when the
    // handle of the library they came from is dropped: the device's open
    // count and the signals of the ports each clipboard makes show it.
    let exec = amiga_sys::Exec::open(37).map_err(|error| error.to_string())?;
    let me = exec.FindTask(None).ok_or("FindTask(NULL) returned NULL")?;
    let state = || {
        let _forbidden = exec.Forbid();
        // SAFETY: the device list cannot change under Forbid, and a clipboard
        // is open, so clipboard.device is in it; the task is this one.
        unsafe {
            let list = &raw mut (*exec.as_raw()).DeviceList;
            let device = amiga_sys::exec::FindName(exec.as_raw(), list, c"clipboard.device".as_ptr().cast());
            ((*device.cast::<t::Library>()).lib_OpenCnt, (*me.as_ptr()).tc_SigAlloc)
        }
    };
    let watched = iffparse.OpenClipboard(UNIT).ok_or("OpenClipboard failed")?;
    let before = state();
    let second = Iffparse::open(37).map_err(|error| error.to_string())?;
    std::mem::forget(second.OpenClipboard(UNIT).ok_or("OpenClipboard failed")?);
    let mut iff = second.AllocIFF().ok_or("AllocIFF failed")?;
    second.InitIFFasClip(&mut iff, second.OpenClipboard(UNIT).ok_or("OpenClipboard failed")?).map_err(iff_error)?;
    std::mem::forget(iff);
    let held = state();
    drop(second);
    let after = state();
    drop(watched);
    if held.0 != before.0 + 2 || held.1 == before.1 || after != before {
        return Err(format!("forgotten clipboards: opens {} before, {} held, {} after; signals {:#x} before, {:#x} held, {:#x} after", before.0, held.0, after.0, before.1, held.1, after.1));
    }
    Ok(())
}
