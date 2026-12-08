//! QOI picture.datatype subclass; streams RGBA pixels into picture.datatype.
#![no_std]

use amiga_core::qoi::{Decoder, Error as QoiError, Source};
use amiga_core::resident::ClassHooks;
use amiga_sys::{alib, datatypes, dos, exec, types as t};

struct Qoi;

#[repr(C)]
struct Bases {
    dos: *mut t::Library,
    datatypes: *mut t::Library,
}

struct DosSource {
    dos: dos::Base,
    file: t::BPTR,
    buffer: [u8; 512],
    pos: usize,
    len: usize,
}

impl DosSource {
    fn new(dos: dos::Base, file: t::BPTR) -> Self {
        Self {
            dos,
            file,
            buffer: [0; 512],
            pos: 0,
            len: 0,
        }
    }
}

impl Source for DosSource {
    fn read_exact(&mut self, mut output: &mut [u8]) -> bool {
        while !output.is_empty() {
            if self.pos == self.len {
                let read =
                    unsafe { dos::Read(self.dos, self.file, self.buffer.as_mut_ptr().cast(), 512) };
                if read <= 0 {
                    return false;
                }
                self.pos = 0;
                self.len = read as usize;
            }
            let count = output.len().min(self.len - self.pos);
            output[..count].copy_from_slice(&self.buffer[self.pos..self.pos + count]);
            self.pos += count;
            output = &mut output[count..];
        }
        true
    }
}

fn get_attr(base: datatypes::Base, object: *mut t::Object, tag: u32) -> Option<u32> {
    let mut value = 0u32;
    let attrs = [
        t::TagItem {
            ti_Tag: tag,
            ti_Data: (&mut value as *mut u32) as u32,
        },
        t::TagItem {
            ti_Tag: t::TAG_DONE,
            ti_Data: 0,
        },
    ];
    (unsafe { datatypes::GetDTAttrsA(base, object, attrs.as_ptr()) } == 1).then_some(value)
}

fn decode(object: *mut t::Object, state: &Bases) -> Result<(), u32> {
    let datatypes = state.datatypes.cast();
    let source_type =
        get_attr(datatypes, object, t::DTA_SourceType).ok_or(t::DTERROR_INVALID_DATA)?;
    if source_type != t::DTST_FILE {
        return Err(t::ERROR_OBJECT_WRONG_TYPE);
    }
    let file = get_attr(datatypes, object, t::DTA_Handle).ok_or(t::DTERROR_COULDNT_OPEN)?;
    if file == 0 {
        return Err(t::DTERROR_COULDNT_OPEN);
    }
    let file = t::BPTR(file as _);
    if unsafe { dos::Seek(state.dos.cast(), file, 0, t::OFFSET_BEGINNING as i32) } < 0 {
        return Err(t::ERROR_SEEK_ERROR);
    }
    let mut decoder = Decoder::new(DosSource::new(state.dos.cast(), file)).map_err(qoi_error)?;
    let header = decoder.header();
    if header.width > i16::MAX as u32 || header.height > i16::MAX as u32 {
        return Err(t::DTERROR_INVALID_DATA);
    }
    let row_bytes = header.width.checked_mul(4).ok_or(t::DTERROR_INVALID_DATA)?;
    let row =
        unsafe { exec::AllocMem(amiga_sys::exec_base(), row_bytes, t::MEMF_PUBLIC) } as *mut u8;
    if row.is_null() {
        return Err(t::ERROR_NO_FREE_STORE);
    }
    let result = decode_rows(object, state, &mut decoder, row, row_bytes);
    unsafe { exec::FreeMem(amiga_sys::exec_base(), row.cast(), row_bytes) };
    result
}

fn decode_rows(
    object: *mut t::Object,
    state: &Bases,
    decoder: &mut Decoder<DosSource>,
    row: *mut u8,
    row_bytes: u32,
) -> Result<(), u32> {
    let header = decoder.header();
    let mut pixel_array = t::pdtBlitPixelArray {
        MethodID: 0,
        pbpa_PixelData: core::ptr::null_mut(),
        pbpa_PixelFormat: 0,
        pbpa_PixelArrayMod: 0,
        pbpa_Left: 0,
        pbpa_Top: 0,
        pbpa_Width: 0,
        pbpa_Height: 0,
    };
    let tags = [
        t::TagItem {
            ti_Tag: t::PDTA_SourceMode,
            ti_Data: t::PMODE_V43,
        },
        t::TagItem {
            ti_Tag: t::DTA_NominalHoriz,
            ti_Data: header.width,
        },
        t::TagItem {
            ti_Tag: t::DTA_NominalVert,
            ti_Data: header.height,
        },
        t::TagItem {
            ti_Tag: t::PDTA_AlphaChannel,
            ti_Data: u32::from(header.channels == 4),
        },
        t::TagItem {
            ti_Tag: t::PDTA_NumColors,
            ti_Data: 256,
        },
        t::TagItem {
            ti_Tag: t::PDTA_ObtainPixelBuffer,
            ti_Data: (&mut pixel_array as *mut _) as u32,
        },
        t::TagItem {
            ti_Tag: t::TAG_DONE,
            ti_Data: 0,
        },
    ];
    unsafe {
        datatypes::SetDTAttrsA(
            state.datatypes.cast(),
            object,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            tags.as_ptr(),
        )
    };
    if get_attr(state.datatypes.cast(), object, t::PDTA_SourceMode) != Some(t::PMODE_V43) {
        return Err(t::DTERROR_NOT_AVAILABLE);
    }
    if pixel_array.pbpa_PixelData.is_null() {
        return Err(t::DTERROR_NOT_AVAILABLE);
    }
    if pixel_array.pbpa_Width < header.width || pixel_array.pbpa_Height < header.height {
        return Err(t::DTERROR_INVALID_DATA);
    }
    if pixel_array.pbpa_PixelFormat == t::PBPAFMT_LUT8 {
        if get_attr(state.datatypes.cast(), object, t::PDTA_NumColors) != Some(256) {
            return Err(t::DTERROR_NOT_AVAILABLE);
        }
        let alpha_off = [
            t::TagItem {
                ti_Tag: t::PDTA_AlphaChannel,
                ti_Data: 0,
            },
            t::TagItem {
                ti_Tag: t::TAG_DONE,
                ti_Data: 0,
            },
        ];
        unsafe {
            datatypes::SetDTAttrsA(
                state.datatypes.cast(),
                object,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                alpha_off.as_ptr(),
            )
        };
        let colors = get_attr(state.datatypes.cast(), object, t::PDTA_ColorRegisters)
            .ok_or(t::DTERROR_NOT_AVAILABLE)? as *mut t::ColorRegister;
        let cregs = get_attr(state.datatypes.cast(), object, t::PDTA_CRegs)
            .ok_or(t::DTERROR_NOT_AVAILABLE)? as *mut u32;
        if colors.is_null() || cregs.is_null() {
            return Err(t::DTERROR_NOT_AVAILABLE);
        }
        for index in 0..256usize {
            let red = ((index >> 5) * 255 / 7) as u8;
            let green = (((index >> 2) & 7) * 255 / 7) as u8;
            let blue = ((index & 3) * 255 / 3) as u8;
            unsafe {
                (*colors.add(index)).red = red;
                (*colors.add(index)).green = green;
                (*colors.add(index)).blue = blue;
                *cregs.add(index * 3) = (red as u32) << 24;
                *cregs.add(index * 3 + 1) = (green as u32) << 24;
                *cregs.add(index * 3 + 2) = (blue as u32) << 24;
            }
        }
    }
    let bitmap = get_attr(state.datatypes.cast(), object, t::PDTA_BitMapHeader)
        .ok_or(t::DTERROR_NOT_AVAILABLE)? as *mut t::BitMapHeader;
    if bitmap.is_null() {
        return Err(t::DTERROR_NOT_AVAILABLE);
    }
    unsafe {
        (*bitmap).bmh_Width = header.width as u16;
        (*bitmap).bmh_Height = header.height as u16;
        (*bitmap).bmh_PageWidth = header.width as i16;
        (*bitmap).bmh_PageHeight = header.height as i16;
        (*bitmap).bmh_Depth = if pixel_array.pbpa_PixelFormat == t::PBPAFMT_LUT8 {
            8
        } else if header.channels == 4 {
            32
        } else {
            24
        };
        (*bitmap).bmh_Masking =
            if header.channels == 4 && pixel_array.pbpa_PixelFormat != t::PBPAFMT_LUT8 {
                t::mskHasAlpha as u8
            } else {
                t::mskNone as u8
            };
    }
    header
        .height
        .checked_mul(pixel_array.pbpa_PixelArrayMod)
        .ok_or(t::DTERROR_INVALID_DATA)?;
    let row = unsafe { core::slice::from_raw_parts_mut(row, row_bytes as usize) };
    for y in 0..header.height {
        for rgba in row.chunks_exact_mut(4) {
            rgba.copy_from_slice(
                &decoder
                    .next_pixel()
                    .map_err(qoi_error)?
                    .ok_or(t::DTERROR_NOT_ENOUGH_DATA)?,
            );
        }
        if pixel_array.pbpa_PixelFormat == t::PBPAFMT_RGBA {
            if pixel_array.pbpa_PixelArrayMod < row_bytes {
                return Err(t::DTERROR_INVALID_DATA);
            }
            let target = unsafe {
                pixel_array
                    .pbpa_PixelData
                    .cast::<u8>()
                    .add(y as usize * pixel_array.pbpa_PixelArrayMod as usize)
            };
            unsafe { core::ptr::copy_nonoverlapping(row.as_ptr(), target, row_bytes as usize) };
        } else if pixel_array.pbpa_PixelFormat == t::PBPAFMT_LUT8 {
            if pixel_array.pbpa_PixelArrayMod < header.width {
                return Err(t::DTERROR_INVALID_DATA);
            }
            let target = unsafe {
                pixel_array
                    .pbpa_PixelData
                    .cast::<u8>()
                    .add(y as usize * pixel_array.pbpa_PixelArrayMod as usize)
            };
            for (x, rgba) in row.chunks_exact(4).enumerate() {
                let alpha = rgba[3] as u16;
                let composite = |value: u8| -> u8 {
                    ((value as u16 * alpha + 255 * (255 - alpha) + 127) / 255) as u8
                };
                let red = composite(rgba[0]) >> 5;
                let green = composite(rgba[1]) >> 5;
                let blue = composite(rgba[2]) >> 6;
                unsafe { *target.add(x) = (red << 5) | (green << 2) | blue };
            }
        } else {
            return Err(t::DTERROR_NOT_AVAILABLE);
        }
    }
    decoder.next_pixel().map_err(qoi_error)?;
    Ok(())
}

fn qoi_error(error: QoiError) -> u32 {
    if error == QoiError::Truncated {
        t::DTERROR_NOT_ENOUGH_DATA
    } else {
        t::DTERROR_INVALID_DATA
    }
}

impl ClassHooks for Qoi {
    const SUPERCLASS: &'static core::ffi::CStr = c"picture.datatype";
    const CLASS_ID: Option<&'static core::ffi::CStr> = Some(c"qoi.datatype");
    const DEPENDENCY: Option<&'static core::ffi::CStr> = Some(c"datatypes/picture.datatype");

    unsafe fn dispatch(class: *mut t::IClass, object: t::APTR, message: t::Msg) -> u32 {
        if message.is_null() {
            return 0;
        }
        if unsafe { (*message).MethodID } != t::OM_NEW {
            return unsafe { amiga_core::resident::super_method(class, object, message) };
        }
        let created = unsafe { amiga_core::resident::super_method(class, object, message) };
        if created == 0 {
            return 0;
        }
        let exec_base = amiga_sys::exec_base();
        let dos = unsafe { exec::OpenLibrary(exec_base, c"dos.library".as_ptr().cast(), 37) };
        if dos.is_null() {
            let mut dispose = [t::OM_DISPOSE];
            unsafe {
                alib::CoerceMethodA(
                    class,
                    created as *mut t::Object,
                    dispose.as_mut_ptr().cast(),
                )
            };
            return 0;
        }
        let datatypes =
            unsafe { exec::OpenLibrary(exec_base, c"datatypes.library".as_ptr().cast(), 39) };
        let result = if datatypes.is_null() {
            Err(t::DTERROR_COULDNT_OPEN)
        } else {
            decode(created as *mut t::Object, &Bases { dos, datatypes })
        };
        if let Err(error) = result {
            unsafe { dos::SetIoErr(dos.cast(), error as i32) };
        }
        unsafe {
            if !datatypes.is_null() {
                exec::CloseLibrary(exec_base, datatypes)
            };
            exec::CloseLibrary(exec_base, dos);
        }
        if result.is_err() {
            let mut dispose = [t::OM_DISPOSE];
            unsafe {
                alib::CoerceMethodA(
                    class,
                    created as *mut t::Object,
                    dispose.as_mut_ptr().cast(),
                )
            };
            0
        } else {
            created
        }
    }
}

amiga_core::export_class!(Qoi);
