//! Reading and writing ILBM pictures with iffparse.library: in files, and
//! on the clipboard.

use crate::ilbm::{self, BMHD, BODY, CAMG, CMAP, FORM, Header, ILBM, Picture};
use crate::sys::Sys;
use amiga_sys::dos::{self, OpenMode};
use amiga_sys::iffparse::{self, Control, Handle, Mode};
use amiga_sys::types::PRIMARY_CLIP;
use amiga_sys::{Dos, Iffparse};
use std::ffi::CStr;
use std::fmt;

/// Why a file could not be read or written as an ILBM.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// AmigaDOS refused; the text is its own.
    Dos(dos::Error, String),
    /// iffparse.library reported a damaged file or a failed read or write.
    Iff(iffparse::Error),
    /// The file is not an IFF file, or holds no ILBM form.
    NotIlbm,
    /// The ILBM form itself is wrong.
    Picture(ilbm::Error),
    /// Fewer bytes went into the file than the picture has.
    ShortWrite,
    /// Ctrl-C.
    Break,
    /// The clipboard could not be opened.
    NoClipboard,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Dos(_, text) => f.write_str(text),
            Error::Iff(error) => match *error {
                iffparse::Error::MANGLED => f.write_str("the IFF file is damaged"),
                iffparse::Error::SYNTAX => f.write_str("the file breaks the IFF syntax"),
                iffparse::Error::READ => f.write_str("the IFF file could not be read to its end"),
                iffparse::Error::WRITE => f.write_str("the IFF file could not be written"),
                iffparse::Error::SEEK => f.write_str("the IFF file could not be positioned"),
                iffparse::Error::NOMEM => f.write_str("iffparse.library ran out of memory"),
                iffparse::Error::EOF => f.write_str("the IFF file ends too early"),
                other => write!(f, "{other}"),
            },
            Error::NotIlbm => f.write_str("not an IFF ILBM picture"),
            Error::Picture(error) => write!(f, "{error}"),
            Error::ShortWrite => f.write_str("the file took fewer bytes than the picture has"),
            Error::Break => f.write_str("interrupted"),
            Error::NoClipboard => f.write_str("the clipboard is not available (it needs iffparse.library 39 and clipboard.device)"),
        }
    }
}

impl From<iffparse::Error> for Error {
    fn from(error: iffparse::Error) -> Error {
        Error::Iff(error)
    }
}

impl From<ilbm::Error> for Error {
    fn from(error: ilbm::Error) -> Error {
        Error::Picture(error)
    }
}

/// A picture read from an ILBM file, and what `--info` reports besides.
pub struct Loaded {
    pub picture: Picture,
    /// The header as the file has it: with its mask and compression.
    pub header: Header,
    pub file_size: u32,
    pub body_size: usize,
}

fn dos_error(sys: &Sys<'_>, error: dos::Error) -> Error {
    Error::Dos(error, sys.fault(error.code))
}

/// Reads the first ILBM form of a file. The parser collects the `BMHD`,
/// `CMAP` and `CAMG` chunks as properties and stops at the `BODY`.
pub fn load(sys: &Sys<'_>, iffparse: &Iffparse, path: &CStr) -> Result<Loaded, Error> {
    let dos: &Dos = sys.dos;
    // The file is declared before the handle that reads from it.
    let file = dos.Open(path, OpenMode::Old).map_err(|error| dos_error(sys, error))?;
    let file_size = dos.ExamineFH(&file).map_err(|error| dos_error(sys, error))?.fib_Size.max(0) as u32;
    let mut iff = iffparse.AllocIFF().ok_or(iffparse::Error::NOMEM)?;
    iffparse.InitIFFasDOS(&mut iff, &file)?;
    let (picture, header, body_size) = read(sys, iffparse, &mut iff, file_size as usize)?;
    Ok(Loaded { picture, header, file_size, body_size })
}

/// Reads the first ILBM form of a handle's stream: the picture, its header
/// as the stream has it, and the size its `BODY` claims. No more than `most`
/// bytes of body are read.
fn read(sys: &Sys<'_>, iffparse: &Iffparse, iff: &mut iffparse::Handle<'_>, most: usize) -> Result<(Picture, Header, usize), Error> {
    match iffparse.OpenIFF(iff, Mode::Read) {
        Err(iffparse::Error::NOTIFF) => return Err(Error::NotIlbm),
        opened => opened?,
    }
    iffparse.PropChunks(iff, &[[ILBM, BMHD], [ILBM, CMAP], [ILBM, CAMG]])?;
    iffparse.StopChunk(iff, ILBM, BODY)?;
    // Leaving the form without having met a BODY also ends the scan, while
    // the form's properties can still be asked for.
    iffparse.StopOnExit(iff, ILBM, FORM)?;
    let body_found = match iffparse.ParseIFF(iff, Control::Scan) {
        Ok(()) => true,
        Err(iffparse::Error::EOC) => false,
        // No ILBM form anywhere in the stream, or no IFF at all.
        Err(iffparse::Error::EOF | iffparse::Error::NOTIFF) => return Err(Error::NotIlbm),
        Err(error) => return Err(error.into()),
    };
    let header = Header::parse(iffparse.FindProp(iff, ILBM, BMHD).ok_or(ilbm::Error::NoHeader)?)?;
    if !body_found {
        return Err(ilbm::Error::NoBody.into());
    }
    let palette = iffparse.FindProp(iff, ILBM, CMAP).map(ilbm::palette_from_cmap).unwrap_or_default();
    let camg = iffparse.FindProp(iff, ILBM, CAMG).and_then(|chunk| chunk.first_chunk::<4>()).map(|bytes| u32::from_be_bytes(*bytes));

    // The chunk says how long it is; the stream says how long it can be.
    let claimed = iffparse.CurrentChunk(iff).map_or(0, |chunk| chunk.size.max(0) as usize);
    let size = claimed.min(most);
    let mut body = Vec::new();
    body.try_reserve_exact(size).map_err(|_| ilbm::Error::NoMemory)?;
    body.resize(size, 0);
    let mut read = 0;
    while read < size {
        if sys.interrupted() {
            return Err(Error::Break);
        }
        // A megabyte at a time, so that Ctrl-C is noticed in a large picture.
        let end = size.min(read + (1 << 20));
        match iffparse.ReadChunkBytes(iff, &mut body[read..end])? {
            0 => break,
            count => read += count,
        }
    }
    Ok((Picture::decode(header, palette, camg, &body[..read])?, header, claimed))
}

/// Writes one chunk of known size.
fn chunk(iffparse: &Iffparse, iff: &mut iffparse::Handle<'_>, id: u32, data: &[u8]) -> Result<(), Error> {
    iffparse.PushChunk(iff, ILBM, id, Some(data.len() as u32))?;
    if iffparse.WriteChunkBytes(iff, data)? != data.len() {
        return Err(Error::ShortWrite);
    }
    Ok(iffparse.PopChunk(iff)?)
}

/// Writes the form to a handle's stream: a file just created, or the clipboard.
fn write(iffparse: &Iffparse, iff: &mut iffparse::Handle<'_>, picture: &Picture, body: &[u8]) -> Result<(), Error> {
    iffparse.OpenIFF(iff, Mode::Write)?;
    // The form and the body are pushed without a size: iffparse seeks back
    // and fills it in when they are popped.
    iffparse.PushChunk(iff, ILBM, FORM, None)?;
    chunk(iffparse, iff, BMHD, &picture.header.to_bytes())?;
    if !picture.palette.is_empty() {
        chunk(iffparse, iff, CMAP, &ilbm::cmap_from_palette(&picture.palette))?;
    }
    if let Some(camg) = picture.camg {
        chunk(iffparse, iff, CAMG, &camg.to_be_bytes())?;
    }
    iffparse.PushChunk(iff, ILBM, BODY, None)?;
    if iffparse.WriteChunkBytes(iff, body)? != body.len() {
        return Err(Error::ShortWrite);
    }
    iffparse.PopChunk(iff)?;
    iffparse.PopChunk(iff)?;
    iffparse.CloseIFF(iff);
    Ok(())
}

/// Writes the form into a file just created.
fn write_file(iffparse: &Iffparse, file: &dos::File<'_>, picture: &Picture, body: &[u8]) -> Result<(), Error> {
    let mut iff = iffparse.AllocIFF().ok_or(iffparse::Error::NOMEM)?;
    iffparse.InitIFFasDOS(&mut iff, file)?;
    write(iffparse, &mut iff, picture, body)
}

/// Puts a picture on the clipboard as an ILBM form, for other programs to
/// paste. Returns the size of its body.
pub fn copy(iffparse: &Iffparse, picture: &Picture) -> Result<usize, Error> {
    let body = picture.encode_body()?;
    write(iffparse, &mut clipboard(iffparse)?, picture, &body)?;
    Ok(body.len())
}

/// The picture on the clipboard, if what it holds is an ILBM form.
pub fn clipboard_picture(sys: &Sys<'_>, iffparse: &Iffparse) -> Result<Picture, Error> {
    // A clip is in memory: its chunk cannot claim more than is there.
    read(sys, iffparse, &mut clipboard(iffparse)?, usize::MAX).map(|(picture, ..)| picture)
}

/// An IFF handle on the primary clipboard unit, not yet open. Dropping it
/// closes the stream and then the clipboard.
fn clipboard(iffparse: &Iffparse) -> Result<Handle<'_>, Error> {
    let clip = iffparse.OpenClipboard(PRIMARY_CLIP as u8).ok_or(Error::NoClipboard)?;
    let mut iff = iffparse.AllocIFF().ok_or(iffparse::Error::NOMEM)?;
    iffparse.InitIFFasClip(&mut iff, clip)?;
    Ok(iff)
}

/// Writes a picture as an ILBM file, its body as the picture's header says
/// (ByteRun1 unless it says otherwise). Returns the size of the body. A file
/// that was created but could not be completed is deleted.
pub fn save(sys: &Sys<'_>, iffparse: &Iffparse, path: &CStr, picture: &Picture) -> Result<usize, Error> {
    let body = picture.encode_body()?;
    let file = sys.dos.Open(path, OpenMode::New).map_err(|error| dos_error(sys, error))?;
    // Close reports what a buffered write could not.
    let written = write_file(iffparse, &file, picture, &body).and_then(|()| sys.dos.Close(file).map_err(|error| dos_error(sys, error)));
    if written.is_err() {
        // Nothing more can be done if the wreck cannot be removed either.
        let _ = sys.dos.DeleteFile(path);
    }
    written.map(|()| body.len())
}
