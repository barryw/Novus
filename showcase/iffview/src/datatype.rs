//! Pictures in any format the system has a data type for, through
//! datatypes.library, and the ASL file requester. Both answer through
//! structures of their own, so this is the second of the two modules with
//! `unsafe` code.

use crate::chip::{self, Planar};
use crate::ilbm::{self, Header, Picture};
use crate::sys::Sys;
use amiga_sys::asl::RequestType;
use amiga_sys::datatypes::{self, DTObject, DataSource};
use amiga_sys::dos::Access;
use amiga_sys::intuition::Window;
use amiga_sys::types as t;
use amiga_sys::{Datatypes, Tags};
use core::ptr::NonNull;
use std::ffi::{CStr, CString};
use std::fmt;

/// Why datatypes.library produced no picture.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// datatypes.library 39 is not there.
    NoLibrary,
    /// The file could not be examined or loaded; the text says why.
    Failed(String),
    /// The file is something else: a sound, a text. The text names it.
    NotPicture(String),
    /// The picture class gave no bitmap, or one that is not planar.
    NoBitMap,
    NoMemory,
    Picture(ilbm::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoLibrary => f.write_str("not an IFF ILBM picture, and there is no datatypes.library 39 to read other formats"),
            Error::Failed(text) => f.write_str(text),
            Error::NotPicture(kind) => write!(f, "not a picture: the file is {kind}"),
            Error::NoBitMap => f.write_str("the picture's data type gave no planar bitmap"),
            Error::NoMemory => f.write_str("not enough chip memory for the picture"),
            Error::Picture(error) => write!(f, "{error}"),
        }
    }
}

/// A picture a data type decoded.
pub struct Loaded {
    pub picture: Picture,
    /// The name of the data type, such as `ILBM` or `GIF`.
    pub kind: String,
}

/// What `IoErr` says after a datatypes call failed, in words.
fn failure(sys: &Sys<'_>, datatypes: &Datatypes) -> Error {
    let code = sys.dos.IoErr();
    let text = match datatypes.GetDTString(code as u32) {
        Some(text) => text.to_string_lossy().into_owned(),
        None => sys.fault(code),
    };
    Error::Failed(text)
}

/// Loads a picture file of any type the system knows: the picture class
/// decodes it into a bitmap, unremapped, and the bitmap and its colours are
/// copied out before the object goes.
pub fn load(sys: &Sys<'_>, path: &CStr) -> Result<Loaded, Error> {
    let datatypes = sys.datatypes.ok_or(Error::NoLibrary)?;
    let kind = {
        let lock = sys.dos.Lock(path, Access::Read).map_err(|error| Error::Failed(sys.fault(error.code)))?;
        let kind = datatypes.ObtainDataTypeA(DataSource::File(&lock)).ok_or_else(|| failure(sys, datatypes))?;
        let name = kind.name().map_or_else(|| "of an unnamed type".to_string(), |name| name.to_string_lossy().into_owned());
        if kind.group_id() != t::GID_PICTURE {
            return Err(Error::NotPicture(name));
        }
        name
    };
    if !amiga_sys::in_process() {
        return Err(Error::Failed("data types need a process".to_string()));
    }

    // `PDTA_Remap` can only be given when the object is made, which the
    // reviewed `NewDTObjectA` has no way to do.
    let tags = Tags::new().tag(t::DTA_GroupID, t::GID_PICTURE).tag(t::PDTA_Remap, false);
    // SAFETY: the name is NUL-terminated, the tag list is terminated and
    // holds two numbers, and the caller is a process.
    let object = NonNull::new(unsafe { datatypes::NewDTObjectA(datatypes.as_raw(), path.as_ptr().cast(), tags.as_ptr()) }).ok_or_else(|| failure(sys, datatypes))?;
    // SAFETY: `NewDTObjectA` just returned the object and nothing else
    // disposes of it; its tags referred to nothing, its name outlives it,
    // and it is never added to a window.
    let object = unsafe { DTObject::from_raw(datatypes, object) };

    let mut layout = t::gpLayout { MethodID: t::DTM_PROCLAYOUT, gpl_GInfo: core::ptr::null_mut(), gpl_Initial: 1 };
    // SAFETY: the object is live and in no window or requester; the message
    // is a complete `gpLayout` for `DTM_PROCLAYOUT`, valid during the call;
    // the caller is a process.
    let laid_out = unsafe { datatypes.DoDTMethodA(object.as_raw(), core::ptr::null_mut::<t::Window>(), core::ptr::null_mut::<t::Requester>(), (&raw mut layout).cast()) };
    if laid_out == 0 {
        return Err(failure(sys, datatypes));
    }

    let mut header: *const t::BitMapHeader = core::ptr::null();
    let mut laid: *mut t::BitMap = core::ptr::null_mut();
    let mut source: *mut t::BitMap = core::ptr::null_mut();
    let mut registers: *const u32 = core::ptr::null();
    let mut colours: u32 = 0;
    let mut mode: u32 = t::INVALID_ID as u32;
    {
        let tags = Tags::new()
            .tag(t::PDTA_BitMapHeader, &mut header)
            .tag(t::PDTA_DestBitMap, &mut laid)
            .tag(t::PDTA_BitMap, &mut source)
            .tag(t::PDTA_CRegs, &mut registers)
            .tag(t::PDTA_NumColors, &mut colours)
            .tag(t::PDTA_ModeID, &mut mode);
        // SAFETY: the object is live, and the data of each tag is the address
        // of a writable longword: a pointer or a number, as the picture class
        // defines these attributes.
        unsafe { datatypes.GetDTAttrsA(object.as_raw(), &tags) };
    }
    // SAFETY: a header the class returned belongs to the object, which lives
    // to the end of this function.
    let (width, height) = unsafe { header.as_ref() }.map(|header| (header.bmh_Width, header.bmh_Height)).ok_or(Error::NoBitMap)?;
    let bitmap = NonNull::new(if laid.is_null() { source } else { laid }).ok_or(Error::NoBitMap)?;
    // SAFETY: the bitmap is the object's and is freed only with it; `bits`
    // is dropped first. datatypes.library 39 means graphics.library 39,
    // which says whether the bitmap is a standard one.
    let bits = unsafe { chip::standard(sys.gfx, bitmap) }.ok_or(Error::NoBitMap)?;
    let v39 = sys.gfx39.ok_or(Error::NoLibrary)?;
    let depth = v39.GetBitMapAttr(&bits, t::BMA_DEPTH).min(u8::MAX as u32) as u8;
    let width = (width as u32).min(v39.GetBitMapAttr(&bits, t::BMA_WIDTH)).min(i16::MAX as u32) as u16;
    let height = (height as u32).min(v39.GetBitMapAttr(&bits, t::BMA_HEIGHT)).min(i16::MAX as u32) as u16;

    let mut planar = Planar::new(sys.gfx, sys.gfx39, width, height, depth).ok_or(Error::NoMemory)?;
    if !planar.copy_from(&bits, 0, 0, width as i16, height as i16) {
        return Err(Error::NoBitMap);
    }
    let mut picture = Picture::new(Header::new(width, height, depth)).map_err(Error::Picture)?;
    crate::display::read_rows(&planar, &mut picture);
    let colours = (colours as usize).min(1 << depth);
    if !registers.is_null() {
        // SAFETY: `PDTA_CRegs` is the object's table of three longwords for
        // each of its `PDTA_NumColors` colours, valid while the object lives.
        let table = unsafe { core::slice::from_raw_parts(registers, colours * 3) };
        picture.palette = table.chunks_exact(3).map(|colour| [(colour[0] >> 24) as u8, (colour[1] >> 24) as u8, (colour[2] >> 24) as u8]).collect();
    }
    picture.camg = (mode != t::INVALID_ID as u32).then_some(mode);
    Ok(Loaded { picture, kind })
}

/// The text of a string the system owns.
///
/// # Safety
/// `text` must be NULL or a NUL-terminated string valid during the call.
unsafe fn copy(text: t::STRPTR) -> CString {
    // SAFETY: the caller's.
    if text.is_null() { CString::default() } else { unsafe { CStr::from_ptr(text.cast()) }.to_owned() }
}

/// Asks for a picture file with the ASL file requester: one to open, or
/// with `save` one to write. The requester opens on the screen of `window`
/// if there is one, and on the default public screen otherwise. `Ok(None)`
/// when the user cancelled.
pub fn ask_file(sys: &Sys<'_>, window: Option<&Window<'_>>, save: bool) -> Result<Option<CString>, &'static str> {
    let asl = sys.asl.ok_or("no file name, and no asl.library to ask for one")?;
    let request = asl.AllocAslRequest(RequestType::File).ok_or("no memory for a file requester")?;
    // These two have the numbers of asl.library 37's `ASL_Hail` and `ASL_Window`.
    let mut tags = Tags::new().tag(t::ASLFR_TitleText, if save { c"Save the picture as" } else { c"Select a picture" });
    if let Some(window) = window {
        tags = tags.tag(t::ASLFR_Window, window.as_raw());
    }
    // The others are asl.library 38's; version 37 has its defaults.
    if asl.version() >= 38 {
        tags = tags.tag(t::ASLFR_InitialPattern, c"#?.(iff|ilbm|lbm|pic)").tag(t::ASLFR_DoPatterns, true).tag(t::ASLFR_RejectIcons, true).tag(t::ASLFR_DoSaveMode, save);
    }
    // SAFETY: the program is a process; the requester is live and used by
    // this call alone; the tags are file requester tags of this version,
    // their strings are static, and the window, if any, is open and stays
    // so through the call, which its borrow ensures.
    if !unsafe { asl.AslRequest(request.as_raw().as_ptr(), Some(&tags)) } {
        return Ok(None);
    }
    // SAFETY: after a true result the requester is a `FileRequester` whose
    // strings are valid until it is used again or freed; they are copied now.
    let (drawer, file) = unsafe {
        let chosen = request.as_raw().cast::<t::FileRequester>().as_ref();
        (copy(chosen.fr_Drawer), copy(chosen.fr_File))
    };
    if file.is_empty() {
        return Ok(None);
    }
    let mut path = [0u8; 512];
    let drawer = drawer.as_bytes();
    if drawer.len() >= path.len() || { path[..drawer.len()].copy_from_slice(drawer); !sys.dos.AddPart(&mut path, &file) } {
        return Err("the selected path is too long");
    }
    Ok(CStr::from_bytes_until_nul(&path).ok().map(CStr::to_owned))
}

/// Allocates and frees a file requester without showing it: all of the
/// requester a test without a user can exercise.
pub fn requester_available(sys: &Sys<'_>) -> Option<bool> {
    Some(sys.asl?.AllocAslRequest(RequestType::File).is_some())
}
