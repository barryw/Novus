//! Picture datatypes: the runtime behind `#[amiga_datatype]`.
//!
//! The class is a public `picture.datatype` subclass. On OM_NEW the
//! superclass opens the source; the class reads it with [`File`] from its
//! start, and the decoder writes the picture through [`Picture::rows`] with
//! `PDTM_WRITEPIXELARRAY`. A failed decode sets the DOS error the
//! [`Error`] names and refuses the object. Every other method is the
//! superclass's.
//!
//! `PDTM_WRITEPIXELARRAY` is `picture.datatype` V43: AmigaOS 3.5 and later,
//! including 3.2. The decoder runs on the task that opens the file, such as
//! MultiView; it may read and allocate, and owns nothing after it returns.

use super::class::close_libraries;
use super::{ClassHooks, catch};
use amiga_sys::{alib, datatypes, dos, exec, exec_base, types as t};
use core::ffi::CStr;
use core::marker::PhantomData;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicPtr, Ordering};

/// Why a picture could not be decoded; each sets a DOS error code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The data is not a valid picture of this format (`DTERROR_INVALID_DATA`).
    Invalid,
    /// The file ended early (`DTERROR_NOT_ENOUGH_DATA`).
    Truncated,
    /// Memory ran out (`ERROR_NO_FREE_STORE`).
    NoMemory,
    /// The system cannot show this picture (`DTERROR_NOT_AVAILABLE`), such as
    /// a `picture.datatype` older than V43.
    Unsupported,
}

impl Error {
    fn code(self) -> u32 {
        match self {
            Error::Invalid => t::DTERROR_INVALID_DATA,
            Error::Truncated => t::DTERROR_NOT_ENOUGH_DATA,
            Error::NoMemory => t::ERROR_NO_FREE_STORE,
            Error::Unsupported => t::DTERROR_NOT_AVAILABLE,
        }
    }
}

const BUFFER: u32 = 4096;

/// The file being opened, read from its start through a buffer.
pub struct File<'a> {
    dos: dos::Base,
    handle: t::BPTR,
    buffer: *mut u8,
    position: usize,
    length: usize,
    _file: PhantomData<&'a mut ()>,
}

impl File<'_> {
    /// Reads up to `output.len()` bytes; `Ok(0)` at the end of the file.
    pub fn read(&mut self, output: &mut [u8]) -> Result<usize, Error> {
        if self.position == self.length {
            // SAFETY: the buffer holds BUFFER bytes; the handle is open for the call.
            let read = unsafe { dos::Read(self.dos, self.handle, self.buffer.cast(), BUFFER as i32) };
            if read < 0 {
                return Err(Error::Invalid);
            }
            self.position = 0;
            self.length = read as usize;
        }
        // SAFETY: position..length of the buffer holds read bytes.
        let available = unsafe {
            core::slice::from_raw_parts(self.buffer.add(self.position), self.length - self.position)
        };
        let count = output.len().min(available.len());
        output[..count].copy_from_slice(&available[..count]);
        self.position += count;
        Ok(count)
    }

    /// Fills `output`, or fails with [`Error::Truncated`] at the end of the file.
    pub fn read_exact(&mut self, mut output: &mut [u8]) -> Result<(), Error> {
        while !output.is_empty() {
            let count = self.read(output)?;
            if count == 0 {
                return Err(Error::Truncated);
            }
            output = &mut output[count..];
        }
        Ok(())
    }
}

/// Lets a [`crate::qoi::Decoder`] read the file: `Decoder::new(&mut *file)`.
impl crate::qoi::Source for &mut File<'_> {
    fn read_exact(&mut self, output: &mut [u8]) -> bool {
        File::read_exact(self, output).is_ok()
    }
}

/// Pixel layout of the rows a decoder writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format<'a> {
    /// Three bytes per pixel: red, green, blue.
    Rgb,
    /// Four bytes per pixel: red, green, blue, alpha (255 opaque).
    Rgba,
    /// One byte per pixel, an index into this palette of 1 to 256 colors.
    Indexed(&'a [[u8; 3]]),
}

/// The picture being built.
pub struct Picture<'a> {
    class: *mut t::IClass,
    object: *mut t::Object,
    datatypes: datatypes::Base,
    written: bool,
    _object: PhantomData<&'a mut ()>,
}

impl Picture<'_> {
    /// Sets the picture to `width` by `height` pixels of `format`, then calls
    /// `fill` for each row from the top with its number and a buffer of
    /// `width` pixels to fill. Once per picture; sizes are 1 to 32767.
    pub fn rows(
        &mut self,
        width: u32,
        height: u32,
        format: Format<'_>,
        mut fill: impl FnMut(u32, &mut [u8]) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let limit = 1..=i16::MAX as u32;
        if self.written || !limit.contains(&width) || !limit.contains(&height) {
            return Err(Error::Invalid);
        }
        let (bytes, depth, pixel_format) = match format {
            Format::Rgb => (3, 24, t::PBPAFMT_RGB),
            Format::Rgba => (4, 32, t::PBPAFMT_RGBA),
            Format::Indexed(colors) if (1..=256).contains(&colors.len()) => {
                let depth = (usize::BITS - (colors.len() - 1).leading_zeros()).max(1);
                (1, depth as u8, t::PBPAFMT_LUT8)
            }
            Format::Indexed(_) => return Err(Error::Invalid),
        };
        let header = self.get(t::PDTA_BitMapHeader).ok_or(Error::Unsupported)? as *mut t::BitMapHeader;
        if header.is_null() {
            return Err(Error::Unsupported);
        }
        // SAFETY: picture.datatype owns the header for the object's life.
        unsafe {
            (*header).bmh_Left = 0;
            (*header).bmh_Top = 0;
            (*header).bmh_Width = width as u16;
            (*header).bmh_Height = height as u16;
            (*header).bmh_PageWidth = width as i16;
            (*header).bmh_PageHeight = height as i16;
            (*header).bmh_Depth = depth;
            (*header).bmh_Masking =
                if format == Format::Rgba { t::mskHasAlpha } else { t::mskNone } as u8;
        }
        let colors = if let Format::Indexed(colors) = format { colors.len() as u32 } else { 0 };
        let mut tags = [
            t::TagItem { ti_Tag: t::PDTA_SourceMode, ti_Data: t::PMODE_V43 },
            t::TagItem { ti_Tag: t::DTA_NominalHoriz, ti_Data: width },
            t::TagItem { ti_Tag: t::DTA_NominalVert, ti_Data: height },
            t::TagItem { ti_Tag: t::PDTA_AlphaChannel, ti_Data: u32::from(format == Format::Rgba) },
            t::TagItem { ti_Tag: t::PDTA_NumColors, ti_Data: colors },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        if colors == 0 {
            tags[4].ti_Tag = t::TAG_DONE;
        }
        // SAFETY: the object is live and the tag list ends with TAG_DONE.
        unsafe { datatypes::SetDTAttrsA(self.datatypes, self.object, null_mut(), null_mut(), tags.as_ptr()) };
        if self.get(t::PDTA_SourceMode) != Some(t::PMODE_V43) {
            return Err(Error::Unsupported);
        }
        if let Format::Indexed(palette) = format {
            let registers = self.get(t::PDTA_ColorRegisters).ok_or(Error::Unsupported)? as *mut t::ColorRegister;
            let cregs = self.get(t::PDTA_CRegs).ok_or(Error::Unsupported)? as *mut u32;
            if registers.is_null() || cregs.is_null() {
                return Err(Error::Unsupported);
            }
            for (index, &[red, green, blue]) in palette.iter().enumerate() {
                // SAFETY: PDTA_NumColors sized both tables for the palette.
                unsafe {
                    *registers.add(index) = t::ColorRegister { red, green, blue };
                    for (channel, value) in [red, green, blue].into_iter().enumerate() {
                        *cregs.add(index * 3 + channel) = u32::from(value) * 0x0101_0101;
                    }
                }
            }
        }
        let row_bytes = width * bytes;
        // SAFETY: freed below on every path.
        let row = unsafe { exec::AllocMem(exec_base(), row_bytes, t::MEMF_ANY) } as *mut u8;
        if row.is_null() {
            return Err(Error::NoMemory);
        }
        let mut result = Ok(());
        for y in 0..height {
            // SAFETY: the allocation holds row_bytes bytes.
            let pixels = unsafe { core::slice::from_raw_parts_mut(row, row_bytes as usize) };
            // A panic in `fill` fails the picture here, so the row is freed.
            match catch(|| fill(y, pixels)) {
                Some(Ok(())) => {}
                Some(Err(error)) => {
                    result = Err(error);
                    break;
                }
                None => {
                    result = Err(Error::Unsupported);
                    break;
                }
            }
            let mut write = t::pdtBlitPixelArray {
                MethodID: t::PDTM_WRITEPIXELARRAY,
                pbpa_PixelData: row.cast(),
                pbpa_PixelFormat: pixel_format,
                pbpa_PixelArrayMod: row_bytes,
                pbpa_Left: 0,
                pbpa_Top: y,
                pbpa_Width: width,
                pbpa_Height: 1,
            };
            // SAFETY: picture.datatype copies the row during the call.
            unsafe { alib::DoSuperMethodA(self.class, self.object, (&mut write as *mut t::pdtBlitPixelArray).cast()) };
        }
        // SAFETY: allocated above with this size.
        unsafe { exec::FreeMem(exec_base(), row.cast(), row_bytes) };
        self.written = result.is_ok();
        result
    }

    fn get(&self, tag: u32) -> Option<u32> {
        let mut value = 0u32;
        let tags = [
            t::TagItem { ti_Tag: tag, ti_Data: (&mut value as *mut u32) as u32 },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        // SAFETY: the object is live and stores one value for the tag.
        (unsafe { datatypes::GetDTAttrsA(self.datatypes, self.object, tags.as_ptr()) } == 1).then_some(value)
    }
}

/// What `#[amiga_datatype]` generates for a datatype; not written by hand.
#[doc(hidden)]
pub trait Decode: 'static {
    const CLASS_ID: &'static CStr;
    fn decode(file: &mut File<'_>, picture: &mut Picture<'_>) -> Result<(), Error>;
}

/// [`ClassHooks`] of a datatype made with `#[amiga_datatype]`.
#[doc(hidden)]
pub struct Datatype<D>(PhantomData<D>);

/// DOS and datatypes.library, opened while the class exists.
static DOS: AtomicPtr<t::Library> = AtomicPtr::new(null_mut());
static DATATYPES: AtomicPtr<t::Library> = AtomicPtr::new(null_mut());

impl<D: Decode> ClassHooks for Datatype<D> {
    const SUPERCLASS: &'static CStr = c"picture.datatype";
    const CLASS_ID: Option<&'static CStr> = Some(D::CLASS_ID);
    const DEPENDENCY: Option<&'static CStr> = Some(c"datatypes/picture.datatype");

    fn initialize(_class: *mut t::IClass) -> bool {
        let exec = exec_base();
        // SAFETY: names are NUL-terminated; expunge closes what opened.
        unsafe {
            DOS.store(exec::OpenLibrary(exec, c"dos.library".as_ptr().cast(), 37), Ordering::Relaxed);
            DATATYPES.store(exec::OpenLibrary(exec, c"datatypes.library".as_ptr().cast(), 39), Ordering::Relaxed);
        }
        !DOS.load(Ordering::Relaxed).is_null() && !DATATYPES.load(Ordering::Relaxed).is_null()
    }

    fn expunge(_user_data: u32) {
        close_libraries(&[&DOS, &DATATYPES]);
    }

    unsafe fn dispatch(class: *mut t::IClass, object: t::APTR, message: t::Msg) -> u32 {
        // SAFETY: live dispatcher arguments.
        unsafe {
            if message.is_null() || (*message).MethodID != t::OM_NEW {
                return super::super_method(class, object, message);
            }
            let created = super::super_method(class, object, message) as *mut t::Object;
            if created.is_null() {
                return 0;
            }
            let dos = DOS.load(Ordering::Relaxed) as dos::Base;
            if let Err(error) = decode::<D>(class, created, dos) {
                dos::SetIoErr(dos, error.code() as i32);
                let mut dispose = [t::OM_DISPOSE];
                alib::CoerceMethodA(class, created, dispose.as_mut_ptr().cast());
                return 0;
            }
            created as u32
        }
    }
}

/// Reads the source of a new picture object and runs the decoder.
///
/// # Safety
/// `object` must be a new object of `class` whose superclass opened its source.
unsafe fn decode<D: Decode>(class: *mut t::IClass, object: *mut t::Object, dos: dos::Base) -> Result<(), Error> {
    let mut picture = Picture {
        class,
        object,
        datatypes: DATATYPES.load(Ordering::Relaxed),
        written: false,
        _object: PhantomData,
    };
    if picture.get(t::DTA_SourceType) != Some(t::DTST_FILE) {
        return Err(Error::Unsupported);
    }
    let handle = picture.get(t::DTA_Handle).unwrap_or(0);
    if handle == 0 {
        return Err(Error::Invalid);
    }
    let handle = t::BPTR(handle as _);
    // SAFETY: the superclass opened the handle; the buffer is freed below.
    unsafe {
        if dos::Seek(dos, handle, 0, t::OFFSET_BEGINNING) < 0 {
            return Err(Error::Invalid);
        }
        let buffer = exec::AllocMem(exec_base(), BUFFER, t::MEMF_ANY) as *mut u8;
        if buffer.is_null() {
            return Err(Error::NoMemory);
        }
        let mut file = File { dos, handle, buffer, position: 0, length: 0, _file: PhantomData };
        // A decoder that panics fails the picture as one that cannot show it,
        // and the buffer is freed all the same.
        let result = catch(|| D::decode(&mut file, &mut picture)).unwrap_or(Err(Error::Unsupported));
        exec::FreeMem(exec_base(), buffer.cast(), BUFFER);
        result?;
    }
    if picture.written { Ok(()) } else { Err(Error::Invalid) }
}
